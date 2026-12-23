# Phase 0 — Feasibility

Status: **PASS** (evidence from the build and logs below).

## Decisions
- Browser engine: CEF `158.0.0` (`cef` crate `=158.0.0`, features `sandbox`, `build-util`).
  Prebuilt distribution: `cef_binary_158.0.7+g8900448+chromium-158.0.8127.108_windows64_minimal`.
- CEF binding: `cef-rs` 158.0.0 (works with the CEF sandbox bootstrap executable).
- Adblock: `adblock` 0.13.10 (Brave adblock-rust), features `embedded-domain-resolver`.
- UI: native Win32 GDI window (`vanish-ui`), CEF browser as a child window.
- Toolchain: Rust 1.99.1 (`rust-toolchain.toml`), target `x86_64-pc-windows-msvc`.

## How the app runs
The app is a `cdylib` (`VanishBrowser.dll`) loaded by the CEF bootstrap executable
(renamed `VanishBrowser.exe`). Both are built from this workspace or copied from
the CEF distribution by `scripts/make_bundle.sh`. The icon and VERSIONINFO are
embedded into the bootstrap copy by `scripts/embed_exe_resources.py`.

## Evidence
- `cargo build -p vanish-app --lib` succeeds.
- Log line at start: `event=app.start version="0.1.0" sandbox_info="1"`.
- Self-test (2026-12-21): renderer child processes run at `Untrusted` integrity
  (5 of 7 children), GPU at `Low`, no child above `Medium`.

## NOT TESTED / limitations
- CEF and Chromium are native components. The project does not claim Chromium is
  written in Rust.
- The network service process runs at Medium integrity (`sandbox=none`), which is
  the Chromium default on Windows.
