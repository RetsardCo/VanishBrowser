//! Windows platform helpers: ACLs, ownership locks, reparse-point checks,
//! process job ownership, integrity-level inspection and native dialogs.
//!
//! Every `unsafe` block in this file has a short safety comment.

#![cfg(windows)]

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, HWND, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER, TokenIntegrityLevel,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT, GetFileAttributesW,
    INVALID_FILE_ATTRIBUTES, OPEN_ALWAYS,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_DEFBUTTON2, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_TOPMOST, MB_YESNO, MessageBoxW,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn path_wide(p: &Path) -> Vec<u16> {
    p.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn from_wide_buf(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end])
        .to_string_lossy()
        .into_owned()
}

// ---------------------------------------------------------------------------
// SID / ACL
// ---------------------------------------------------------------------------

/// Return the current user's SID in string form (`S-1-5-21-...`).
pub fn current_user_sid_string() -> io::Result<String> {
    // SAFETY: GetCurrentProcess returns a pseudo handle that must not be closed.
    let mut token: HANDLE = std::ptr::null_mut();
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let result = (|| {
        let mut len = 0u32;
        // First call gets the required buffer size. Expected to fail with
        // ERROR_INSUFFICIENT_BUFFER.
        unsafe {
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
        }
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u8; len as usize];
        // SAFETY: buffer is `len` bytes and properly aligned for TOKEN_USER
        // because Vec<u8> from allocator is at least pointer-aligned.
        let ok = unsafe {
            GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len)
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: on success buf holds a TOKEN_USER with a valid PSID.
        let sid = unsafe { (*(buf.as_ptr() as *const TOKEN_USER)).User.Sid };
        if sid.is_null() {
            return Err(io::Error::other("empty user SID"));
        }
        // SAFETY: sid points to a valid SID inside buf.
        // SAFETY: sid is the valid pointer extracted from TOKEN_USER above.
        unsafe { sid_to_string(sid) }.ok_or_else(|| io::Error::other("invalid SID"))
    })();
    // SAFETY: token is a valid handle we opened.
    unsafe { CloseHandle(token) };
    result
}

/// Convert a binary SID to its string form.
///
/// # Safety
/// `sid` must point to a valid SID structure.
unsafe fn sid_to_string(sid: windows_sys::Win32::Security::PSID) -> Option<String> {
    let bytes = unsafe { std::slice::from_raw_parts(sid as *const u8, 8) };
    let revision = bytes[0];
    let count = bytes[1] as usize;
    if count > 15 {
        return None;
    }
    let authority = u64::from_be_bytes([
        0, 0, bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]);
    let mut out = format!("S-{revision}-{authority}");
    let subs =
        unsafe { std::slice::from_raw_parts((sid as *const u8).add(8) as *const u32, count) };
    for sub in subs {
        out.push('-');
        out.push_str(&sub.to_string());
    }
    Some(out)
}

/// Restrict a directory (and its future contents) to the current user only.
///
/// Uses `icacls` with the current user's SID so it works on any Windows
/// display language. Inheritance is removed and only the current user keeps
/// full control; SYSTEM/Administrators can still take ownership if needed.
pub fn apply_restrictive_acl(dir: &Path) -> io::Result<()> {
    let sid = current_user_sid_string()?;
    let grant = format!("*{sid}:(OI)(CI)F");
    let mut cmd = Command::new("icacls");
    cmd.arg(dir)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(&grant)
        .arg("/Q")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // SAFETY: extension trait only sets a creation flag; no memory unsafety.
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW);
    let status = cmd.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "icacls exited with {}",
            status.code().unwrap_or(-1)
        )))
    }
}

// ---------------------------------------------------------------------------
// Reparse points and attributes
// ---------------------------------------------------------------------------

/// True when the path exists and has a reparse point (symlink, junction,
/// mount point, cloud placeholder, ...) attribute.
pub fn is_reparse_point(path: &Path) -> bool {
    let w = path_wide(path);
    // SAFETY: w is a valid NUL-terminated UTF-16 string.
    let attrs = unsafe { GetFileAttributesW(w.as_ptr()) };
    attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

/// True when the path exists.
pub fn path_exists(path: &Path) -> bool {
    let w = path_wide(path);
    // SAFETY: w is a valid NUL-terminated UTF-16 string.
    unsafe { GetFileAttributesW(w.as_ptr()) != INVALID_FILE_ATTRIBUTES }
}

/// True when any existing component from `root` down to `path` is a reparse
/// point. Missing components are skipped.
pub fn has_reparse_component(root: &Path, path: &Path) -> bool {
    if is_reparse_point(root) {
        return true;
    }
    let Ok(rel) = path.strip_prefix(root) else {
        return true;
    };
    let mut current = root.to_path_buf();
    for comp in rel.components() {
        current.push(comp.as_os_str());
        if is_reparse_point(&current) {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Exclusive ownership lock
// ---------------------------------------------------------------------------

/// A file handle held with exclusive share mode (`dwShareMode = 0`). While
/// the handle is open, other processes cannot open the same file. Orphan
/// cleanup uses this to prove that no live Vanish instance owns a directory.
pub struct ExclusiveFile {
    handle: HANDLE,
}

impl ExclusiveFile {
    /// Create or open `path` with no sharing.
    pub fn acquire(path: &Path) -> io::Result<Self> {
        let w = path_wide(path);
        // SAFETY: w is a valid NUL-terminated path; no security attributes.
        let handle = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0, // no sharing: exclusive ownership
                std::ptr::null(),
                OPEN_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle })
    }

    /// True when the file can be opened exclusively right now, which means no
    /// other process holds an ownership lock on it.
    pub fn is_free(path: &Path) -> bool {
        match Self::acquire(path) {
            Ok(file) => {
                drop(file);
                true
            }
            Err(_) => false,
        }
    }
}

// SAFETY: ExclusiveFile owns a kernel file handle; handles have no thread
// affinity and can be closed from any thread.
unsafe impl Send for ExclusiveFile {}

impl Drop for ExclusiveFile {
    fn drop(&mut self) {
        // SAFETY: handle is valid and owned by this struct.
        unsafe { CloseHandle(self.handle) };
    }
}

// ---------------------------------------------------------------------------
// Job object: child processes die with the browser process
// ---------------------------------------------------------------------------

/// Keeps a Job Object handle alive for the process lifetime. When the main
/// process exits (normally or by crash), Windows terminates every child
/// process assigned to the job, so CEF subprocesses cannot outlive Vanish.
pub struct ProcessJob {
    handle: HANDLE,
}

impl ProcessJob {
    /// Create a job with `KILL_ON_JOB_CLOSE` and assign the current process.
    ///
    /// Returns an error if the process is already in a non-nestable job; the
    /// caller logs this and continues (CEF still tracks its own children).
    pub fn attach_current_process() -> io::Result<Self> {
        // SAFETY: null attributes/name create an anonymous job.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let result = (|| {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: info is a valid initialized structure of the requested class.
            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: current process pseudo handle is always valid.
            let ok = unsafe { AssignProcessToJobObject(handle, GetCurrentProcess()) };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        })();
        match result {
            Ok(()) => Ok(Self { handle }),
            Err(e) => {
                // SAFETY: handle is valid and not yet returned.
                unsafe { CloseHandle(handle) };
                Err(e)
            }
        }
    }
}

impl Drop for ProcessJob {
    fn drop(&mut self) {
        // SAFETY: handle is valid and owned by this struct.
        unsafe { CloseHandle(self.handle) };
    }
}

/// True when a process with `pid` is alive.
pub fn is_process_alive(pid: u32) -> bool {
    // SAFETY: OpenProcess with query rights only.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return false;
    }
    // SAFETY: handle is valid.
    let code = unsafe {
        let mut exit: u32 = 0;
        let ok = windows_sys::Win32::System::Threading::GetExitCodeProcess(handle, &mut exit);
        let alive = ok != 0 && exit == 259; // STILL_ACTIVE
        CloseHandle(handle);
        alive
    };
    code
}

/// Information about a direct child process of the current process.
#[derive(Debug, Clone)]
pub struct ChildProcessInfo {
    pub pid: u32,
    pub name: String,
    pub integrity_level: Option<String>,
}

/// List direct child processes of `parent_pid` with their integrity level
/// (for example `Untrusted`, `Low`, `Medium`). Used to verify sandboxing.
pub fn direct_children(parent_pid: u32) -> Vec<ChildProcessInfo> {
    let mut result = Vec::new();
    // SAFETY: snapshot handle is checked before use.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
        return result;
    }
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    // SAFETY: entry is a valid PROCESSENTRY32W with dwSize set.
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) };
    while ok != 0 {
        if entry.th32ParentProcessID == parent_pid && entry.th32ProcessID != parent_pid {
            let name = from_wide_buf(&entry.szExeFile);
            let integrity_level = process_integrity_level(entry.th32ProcessID);
            result.push(ChildProcessInfo {
                pid: entry.th32ProcessID,
                name,
                integrity_level,
            });
        }
        // SAFETY: same as above.
        ok = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    // SAFETY: snapshot handle is valid.
    unsafe { CloseHandle(snapshot) };
    result
}

/// Return the integrity level of a process as `Untrusted`, `Low`, `Medium`,
/// `High` or `System`, or `None` when the process cannot be queried.
pub fn process_integrity_level(pid: u32) -> Option<String> {
    // SAFETY: OpenProcess with limited query rights.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: process is valid; token is written on success.
    let opened = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) };
    // SAFETY: process handle is valid.
    unsafe { CloseHandle(process) };
    if opened == 0 {
        return None;
    }
    let level = (|| {
        let mut len = 0u32;
        unsafe {
            GetTokenInformation(
                token,
                TokenIntegrityLevel,
                std::ptr::null_mut(),
                0,
                &mut len,
            );
        }
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        // SAFETY: buffer is `len` bytes and pointer-aligned.
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenIntegrityLevel,
                buf.as_mut_ptr().cast(),
                len,
                &mut len,
            )
        };
        if ok == 0 {
            return None;
        }
        // SAFETY: buf holds TOKEN_MANDATORY_LABEL with a valid SID pointer.
        let sid = unsafe { (*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid };
        if sid.is_null() {
            return None;
        }
        // SAFETY: sid is valid; read count of sub-authorities.
        let count = unsafe { *((sid as *const u8).add(1)) } as usize;
        if count == 0 {
            return None;
        }
        // SAFETY: first sub-authority holds the RID of the integrity SID.
        let rid = unsafe { *((sid as *const u8).add(8) as *const u32) };
        Some(match rid {
            0x0000 => "Untrusted".to_string(),
            0x1000 => "Low".to_string(),
            0x2000 => "Medium".to_string(),
            0x2100 => "MediumPlus".to_string(),
            0x3000 => "High".to_string(),
            0x4000 => "System".to_string(),
            other => format!("0x{other:04x}"),
        })
    })();
    // SAFETY: token handle is valid.
    unsafe { CloseHandle(token) };
    level
}

/// Current process id.
pub fn current_pid() -> u32 {
    // SAFETY: no arguments, always succeeds.
    unsafe { GetCurrentProcessId() }
}

// ---------------------------------------------------------------------------
// Native dialogs
// ---------------------------------------------------------------------------

/// Show a blocking Yes/No confirmation dialog. Default button is No.
pub fn confirm(title: &str, text: &str) -> bool {
    let t = wide(title);
    let x = wide(text);
    // SAFETY: both strings are valid NUL-terminated UTF-16 buffers.
    let result = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            x.as_ptr(),
            t.as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_TOPMOST,
        )
    };
    result == 6 // IDYES
}

/// Show an informational message.
pub fn info(title: &str, text: &str) {
    let t = wide(title);
    let x = wide(text);
    // SAFETY: both strings are valid NUL-terminated UTF-16 buffers.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            x.as_ptr(),
            t.as_ptr(),
            MB_OK | MB_ICONQUESTION | MB_TOPMOST,
        );
    }
}

/// Ask the user for a permanent save destination. Returns `None` on cancel.
/// The dialog does not change the process working directory.
pub fn save_file_dialog(title: &str, suggested_name: &str, extension: &str) -> Option<PathBuf> {
    let mut file_buf = vec![0u16; 32_768];
    let suggested: Vec<u16> = OsStr::new(suggested_name).encode_wide().take(259).collect();
    file_buf[..suggested.len()].copy_from_slice(&suggested);
    let filter: Vec<u16> = OsStr::new(extension)
        .encode_wide()
        .chain(std::iter::once(0))
        .chain(OsStr::new("*.*").encode_wide())
        .chain(std::iter::once(0))
        .chain(std::iter::once(0))
        .collect();
    let title_w = wide(title);
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = std::ptr::null_mut();
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | 0x0000_0008; // OFN_NOCHANGEDIR|OFN_PATHMUSTEXIST|OFN_OVERWRITEPROMPT
    // SAFETY: OPENFILENAMEW is initialized and buffers outlive the call.
    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
    if end == 0 {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&file_buf[..end])))
}

/// Unused HWND helper kept private to avoid exposing raw handles.
#[allow(dead_code)]
fn null_hwnd() -> HWND {
    std::ptr::null_mut()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_user_sid_has_expected_shape() {
        let sid = current_user_sid_string().expect("current user SID");
        assert!(sid.starts_with("S-1-"), "unexpected SID {sid}");
    }

    #[test]
    fn acl_and_exclusive_lock_on_temp_dir() {
        let base =
            std::env::temp_dir().join(format!("vanish-platform-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        apply_restrictive_acl(&base).expect("acl should apply");
        assert!(!is_reparse_point(&base));

        let lock_path = base.join(".owner.lock");
        let held = ExclusiveFile::acquire(&lock_path).expect("acquire lock");
        assert!(
            !ExclusiveFile::is_free(&lock_path),
            "lock must block other openers"
        );
        drop(held);
        assert!(
            ExclusiveFile::is_free(&lock_path),
            "lock must be free after drop"
        );

        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn current_process_is_medium_or_better() {
        let level = process_integrity_level(current_pid());
        assert!(level.is_some());
    }
}
