//! Windows sandbox entry point.
//!
//! With CEF M138+ the client is a DLL loaded by the CEF `bootstrap.exe`
//! (renamed to `vanish-browser.exe`). The bootstrap creates the sandbox
//! information object and calls `RunWinMain`.

use cef::sys;

/// Entry point called by the CEF bootstrap executable.
///
/// # Safety
/// Called by `bootstrap.exe` with a valid module instance and sandbox info
/// pointer. The pointer is passed unchanged to CEF.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RunWinMain(
    instance: sys::HINSTANCE,
    _command_line: *const u8,
    _command_show: i32,
    sandbox_info: *mut u8,
) -> i32 {
    // Configure the CEF API version before any CEF function is called.
    let hash = cef::api_hash(sys::CEF_API_VERSION_LAST, 0);
    if hash.is_null() {
        return 1;
    }
    let main_args = cef::MainArgs { instance };
    let args = cef::args::Args::from(main_args);
    let Some(cmd_line) = args.as_cmd_line() else {
        return 1;
    };
    crate::entry::run(args.as_main_args(), &cmd_line, sandbox_info)
}
