//! Process entry logic shared by the bootstrap DLL.

use std::path::PathBuf;
use std::sync::Arc;

use cef::{CefString, CommandLine, ImplCommandLine, MainArgs};
use vanish_core::log;
use vanish_core::version;
use vanish_platform as platform;
use vanish_session::{RuntimeRoot, SessionPhase};
use vanish_ui::{Chrome, UiHost};

use crate::host::AppHost;
use crate::selftest;
use crate::state::{self, AppState};

/// Read `--name=value` or `--name value` from the real process arguments.
///
/// The CEF command-line wrapper joins arguments with spaces, which breaks
/// values that contain spaces on Windows, so switches that carry paths are
/// read from the OS argument list directly.
fn arg_value(name: &str) -> Option<String> {
    let prefix = format!("--{name}=");
    let bare = format!("--{name}");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(v) = arg.strip_prefix(&prefix) {
            return Some(v.to_string());
        }
        if arg == bare {
            return args.next();
        }
    }
    None
}

/// True while a self-test run is active. Dialogs are skipped then so an
/// unattended test run never blocks on a message box.
static SELFTEST_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn show_error(title: &str, text: &str) {
    if SELFTEST_ACTIVE.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    platform::info(title, text);
}

/// Run the application. Returns the process exit code.
pub fn run(main_args: &MainArgs, cmd: &CommandLine, sandbox_info: *mut u8) -> i32 {
    // Logging first (best effort). The log holds event names and numbers only.
    let logs = vanish_core::paths::logs_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("Vanish").join("logs"));
    let _ = std::fs::create_dir_all(&logs);
    log::init(&logs.join("vanish.log"));

    let selftest_mode = arg_value("vanish-selftest");
    let selftest_report = arg_value("vanish-selftest-report");
    if selftest_mode.is_some() {
        SELFTEST_ACTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    // The same app object is used for the browser process and for CEF child
    // processes, so the render process can inject the YouTube ad skipper.
    let mut app = vanish_cef::build_app(Arc::new(state::on_cef_ready));
    let ret = cef::execute_process(Some(main_args), Some(&mut app), sandbox_info);
    if ret >= 0 {
        // Subprocess: CEF handled the process.
        return ret;
    }
    let type_switch = CefString::from("type");
    if cmd.has_switch(Some(&type_switch)) != 0 {
        log::event("app.unexpected_subprocess", &[]);
        log::shutdown();
        return 1;
    }

    log::event(
        "app.start",
        &[
            ("version", version::APP_VERSION),
            (
                "sandbox_info",
                if sandbox_info.is_null() { "0" } else { "1" },
            ),
            ("selftest", if selftest_mode.is_some() { "1" } else { "0" }),
        ],
    );

    // Keep all CEF child processes in a kill-on-close job object.
    let _job = match platform::ProcessJob::attach_current_process() {
        Ok(j) => Some(j),
        Err(e) => {
            log::event("app.job_failed", &[("error", &e.to_string())]);
            None
        }
    };

    let Some(runtime_root) = vanish_core::paths::runtime_root() else {
        show_error(
            "Vanish Browser",
            "Vanish could not find a local application data folder.",
        );
        log::shutdown();
        return 1;
    };
    let (runtime, orphan) = match RuntimeRoot::create(&runtime_root) {
        Ok(v) => v,
        Err(e) => {
            log::event("app.runtime_failed", &[]);
            show_error(
                "Vanish Browser",
                &format!("Vanish could not prepare its temporary folder.\n\n{e}"),
            );
            log::shutdown();
            return 1;
        }
    };
    log::event(
        "runtime.created",
        &[
            ("orphans_removed", &orphan.removed.len().to_string()),
            ("orphans_failed", &orphan.failed.len().to_string()),
            ("orphans_skipped", &orphan.skipped.len().to_string()),
        ],
    );
    let launch_dir = runtime.path().to_path_buf();

    let app_state = state::create_state(runtime, orphan.removed.len(), orphan.failed.len());
    if !state::install_state(app_state) {
        log::event("app.state_exists", &[]);
        log::shutdown();
        return 1;
    }
    if let Some(mode) = selftest_mode {
        let report = selftest_report
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("vanish-selftest-report.json"));
        state::with_state(|st| {
            st.selftest = Some(selftest::Runner::new(mode, report));
        });
    }

    let host: Arc<dyn UiHost> = Arc::new(AppHost);
    let chrome = match Chrome::create(host) {
        Ok(c) => c,
        Err(e) => {
            log::event("app.ui_failed", &[("error", &e.0)]);
            let rt = state::with_state(|st| st.runtime.take()).flatten();
            if let Some(rt) = rt {
                let _ = rt.finish();
            }
            drop(_job);
            show_error(
                "Vanish Browser",
                &format!("Vanish could not create its window.\n\n{}", e.0),
            );
            log::shutdown();
            return 1;
        }
    };
    state::install_chrome(chrome);

    // The global CEF cache root is the launch's sessions directory. Each
    // session's cache path is a direct child of it (required by CEF 158 for
    // disk-backed per-session profiles).
    let sessions_root =
        state::with_state(|st| st.sessions_root.clone()).unwrap_or_else(|| launch_dir.clone());
    let settings = vanish_cef::build_settings(&sessions_root);
    let ok = cef::initialize(
        Some(main_args),
        Some(&settings),
        Some(&mut app),
        sandbox_info,
    );
    if ok == 0 {
        log::event("cef.init_failed", &[]);
        if let Some(chrome) = state::chrome() {
            chrome.destroy();
        }
        let rt = state::with_state(|st| st.runtime.take()).flatten();
        if let Some(rt) = rt {
            let _ = rt.finish();
        }
        drop(_job);
        show_error(
            "Vanish Browser",
            "Vanish could not start the Chromium engine.",
        );
        log::shutdown();
        return 1;
    }
    log::event("cef.initialized", &[]);

    cef::run_message_loop();
    state::set_ui_alive(false);

    // Take the state apart before CEF shuts down so browsers and request
    // contexts are released first.
    let (runtime_opt, failed_sessions, launch_dir, ran, failed) = {
        let mut guard = state::lock_state();
        match guard.take() {
            Some(mut st) => {
                let failed_sessions = st
                    .sessions
                    .iter()
                    .filter(|s| s.machine.phase() == SessionPhase::CleanupFailed)
                    .count();
                for s in st.sessions.iter_mut() {
                    s.tabs.clear();
                    s.context = None;
                }
                let (ran, failed) = selftest::outcome();
                (
                    st.runtime.take(),
                    failed_sessions,
                    st.launch_dir.clone(),
                    ran,
                    failed,
                )
            }
            None => (None, 0, launch_dir.clone(), false, 0),
        }
    };

    cef::shutdown();

    let mut exit_code = 0;
    if let Some(rt) = runtime_opt {
        if failed_sessions > 0 {
            exit_code = 2;
            let _ = rt;
            log::event(
                "app.exit_cleanup_incomplete",
                &[("failed_sessions", &failed_sessions.to_string())],
            );
            show_error(
                "Vanish Browser",
                &format!(
                    "Cleanup incomplete.\n\n{failed_sessions} session folder(s) could not be deleted and were kept here:\n{}\n\nVanish will try again the next time it starts.",
                    launch_dir.display()
                ),
            );
        } else if let Err(e) = rt.finish() {
            // All session folders are verified gone. What can remain in the
            // launch folder is Chromium's own installation-level cache, which
            // the engine keeps open until this process exits. The next launch
            // removes it through the validated orphan cleanup.
            log::event("runtime.cleanup_deferred", &[("error", &e.to_string())]);
        }
    }
    if ran && failed > 0 {
        exit_code = 3;
    }
    log::event(
        "app.exit",
        &[
            ("code", &exit_code.to_string()),
            ("cleanup_failed_sessions", &failed_sessions.to_string()),
        ],
    );
    drop(_job);
    log::shutdown();
    exit_code
}

/// Create the initial state without a window (used by the self-test harness
/// error path).
#[allow(dead_code)]
pub fn make_state(runtime: RuntimeRoot) -> AppState {
    state::create_state(runtime, 0, 0)
}
