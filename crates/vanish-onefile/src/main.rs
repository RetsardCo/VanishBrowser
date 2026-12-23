//! Single-file portable launcher for Vanish Browser.
//!
//! One `.exe` carries the complete portable browser package compressed after
//! its own code. On the first start it unpacks the package into
//! `%LOCALAPPDATA%\VanishBrowser\OneFile\<payload-key>` and then starts
//! `VanishBrowser.exe` from there. Later starts reuse the unpacked copy.
//! The unpacked copy has the portable marker, so settings, filters and logs
//! stay in its `VanishData` folder.

#![windows_subsystem = "windows"]

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::bufread::DeflateDecoder;

const FOOTER_MAGIC: &[u8; 8] = b"VNSH1F01";
const FOOTER_LEN: u64 = 8 + 8 + 32;
const MAX_FILES: u32 = 4096;
const MAX_NAME: usize = 512;
const MAX_FILE: u64 = 2 * 1024 * 1024 * 1024;

/// Footer at the end of the launcher file: payload length, SHA-256 of the
/// payload (its first 8 bytes name the cache folder), magic.
struct Footer {
    offset: u64,
    len: u64,
    key: String,
}

fn invalid(msg: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn read_u8<R: Read>(r: &mut R) -> io::Result<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

fn read_u16<R: Read>(r: &mut R) -> io::Result<u16> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}

fn read_u32<R: Read>(r: &mut R) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64<R: Read>(r: &mut R) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_footer(exe: &Path) -> io::Result<Footer> {
    let mut f = File::open(exe)?;
    let file_len = f.metadata()?.len();
    if file_len < FOOTER_LEN {
        return Err(invalid("this file has no Vanish payload"));
    }
    f.seek(SeekFrom::Start(file_len - FOOTER_LEN))?;
    let mut buf = [0u8; 48];
    f.read_exact(&mut buf)?;
    if &buf[40..48] != FOOTER_MAGIC {
        return Err(invalid("this file has no Vanish payload"));
    }
    let len = u64::from_le_bytes(buf[0..8].try_into().unwrap());
    if len == 0 || FOOTER_LEN + len > file_len {
        return Err(invalid("the Vanish payload size is invalid"));
    }
    let mut key = String::new();
    for b in &buf[8..16] {
        key.push_str(&format!("{b:02x}"));
    }
    Ok(Footer {
        offset: file_len - FOOTER_LEN - len,
        len,
        key,
    })
}

/// Relative path from the archive; rejects absolute paths, backslashes,
/// drive letters and `..` parts.
fn safe_rel(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('\\') || name.contains(':') {
        return None;
    }
    let mut out = PathBuf::new();
    for part in name.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

fn extract_to(exe: &Path, footer: &Footer, dir: &Path) -> io::Result<()> {
    let mut f = File::open(exe)?;
    f.seek(SeekFrom::Start(footer.offset))?;
    let mut reader = BufReader::with_capacity(1 << 20, f.take(footer.len));
    let count = read_u32(&mut reader)?;
    if count == 0 || count > MAX_FILES {
        return Err(invalid("the Vanish payload is damaged"));
    }
    for _ in 0..count {
        let name_len = read_u16(&mut reader)? as usize;
        if name_len == 0 || name_len > MAX_NAME {
            return Err(invalid("the Vanish payload is damaged"));
        }
        let mut nb = vec![0u8; name_len];
        reader.read_exact(&mut nb)?;
        let name = String::from_utf8(nb).map_err(|_| invalid("the Vanish payload is damaged"))?;
        let rel = safe_rel(&name).ok_or_else(|| invalid("the Vanish payload has an unsafe file name"))?;
        let method = read_u8(&mut reader)?;
        let size = read_u64(&mut reader)?;
        if size > MAX_FILE {
            return Err(invalid("the Vanish payload is damaged"));
        }
        let out_path = dir.join(&rel);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::new(File::create(&out_path)?);
        let copied = match method {
            0 => {
                let mut limited = (&mut reader).take(size);
                io::copy(&mut limited, &mut out)?
            }
            1 => {
                let mut dec = DeflateDecoder::new(&mut reader);
                io::copy(&mut dec, &mut out)?
            }
            _ => return Err(invalid("the Vanish payload is damaged")),
        };
        out.flush()?;
        drop(out);
        if copied != size {
            return Err(invalid("the Vanish payload is damaged"));
        }
    }
    Ok(())
}

fn cache_root() -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| invalid("LOCALAPPDATA is not set"))?;
    Ok(base.join("VanishBrowser").join("OneFile"))
}

fn is_ready(dir: &Path, key: &str) -> bool {
    fs::read_to_string(dir.join(".ready"))
        .map(|s| s.trim() == key)
        .unwrap_or(false)
}

/// Unpack the payload if needed and return the folder that holds
/// `VanishBrowser.exe`.
fn ensure_unpacked(exe: &Path, footer: &Footer) -> io::Result<PathBuf> {
    let root = cache_root()?;
    fs::create_dir_all(&root)?;
    let dir = root.join(&footer.key);
    if is_ready(&dir, &footer.key) {
        return Ok(dir);
    }
    let tmp = root.join(format!("{}.tmp{}", footer.key, std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    if let Err(e) = extract_to(exe, footer, &tmp) {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    fs::write(tmp.join(".ready"), &footer.key)?;
    // A folder without a matching marker is a leftover of an interrupted run.
    if dir.exists() && !is_ready(&dir, &footer.key) {
        let _ = fs::remove_dir_all(&dir);
    }
    match fs::rename(&tmp, &dir) {
        Ok(()) => Ok(dir),
        Err(_) => {
            let _ = fs::remove_dir_all(&tmp);
            // Another start of the same build may have unpacked it first.
            if is_ready(&dir, &footer.key) {
                Ok(dir)
            } else {
                Err(invalid("could not move the unpacked browser files into place"))
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn fail(text: &str) {
    let title = wide("Vanish Browser");
    let body = wide(text);
    // SAFETY: both strings are valid, null-terminated UTF-16 buffers that
    // outlive the call.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            std::ptr::null_mut(),
            body.as_ptr(),
            title.as_ptr(),
            0x10, // MB_ICONERROR
        );
    }
}

fn run() -> i32 {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            fail(&format!("Vanish could not find its own file.\n\n{e}"));
            return 1;
        }
    };
    let footer = match read_footer(&exe) {
        Ok(f) => f,
        Err(e) => {
            fail(&format!("Vanish could not read its browser payload.\n\n{e}"));
            return 1;
        }
    };
    let dir = match ensure_unpacked(&exe, &footer) {
        Ok(d) => d,
        Err(e) => {
            fail(&format!(
                "Vanish could not unpack its browser files.\n\n{e}\n\nCheck that the disk has about 500 MB free."
            ));
            return 1;
        }
    };
    let app = dir.join("VanishBrowser.exe");
    if !app.is_file() {
        fail("Vanish could not find VanishBrowser.exe in its unpacked folder.");
        return 1;
    }
    match Command::new(&app)
        .args(std::env::args_os().skip(1))
        .current_dir(&dir)
        .status()
    {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            fail(&format!("Vanish could not start the browser.\n\n{e}"));
            1
        }
    }
}

fn main() {
    std::process::exit(run());
}
