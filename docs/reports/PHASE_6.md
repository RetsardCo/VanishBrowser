# Phase 6 — Packaging and release

Status: **Release package built; installer scripts written; signing and
clean-machine install test NOT DONE**.

## Built
- Icon: `assets/icons/vanish.ico` (16–256 px) and `assets/icons/vanish-icon-256.png`
  from the Vanish "V" logo. Embedded into `VanishBrowser.dll` (winres) and
  `VanishBrowser.exe` (Win32 resource API via `scripts/embed_exe_resources.py`).
- VERSIONINFO: Product "Vanish Browser", version 0.1.0.0, company "Vanish Browser
  Project", MIT copyright notice. Verified with PowerShell `VersionInfo`.
- Release build: `cargo build --release -p vanish-app --lib`.
- Package: `scripts/make_release.sh` builds
  `release/VanishBrowser-0.1.0-win64/` and `release/VanishBrowser-0.1.0-win64.zip`.
- Notices: `docs/release/THIRD_PARTY_NOTICES.md` (CEF/Chromium, adblock MPL-2.0,
  filter list attribution, Rust crates) and `LICENSE` (MIT).
- SBOM: `release/VanishBrowser-0.1.0.sbom.cdx.json` (CycloneDX 1.5) from
  `cargo metadata --locked`.
- Installer: `scripts/install.ps1` (per-user, no admin rights; Start Menu
  shortcut; HKCU uninstall entry; `-Uninstall`). Optional Inno Setup script
  `scripts/vanish.iss` (not compiled: Inno Setup is not installed here).

## Evidence
- Debug bundle self-test: 11/11 pass, exit 0, with resource-embedded exe.
- Release package self-test (2026-12-21): two runs, exit 0, 11/11 pass; run 2 removed run 1's
  leftover launch folder (`orphans_removed="1"`).
- Installer (package `install.ps1 -InstallDir <temp> -NoShortcuts -NoRegistry`): copied 22 files;
  self-test from the installed folder 11/11 pass, exit 0; `-Uninstall` removed the folder and left
  `%LOCALAPPDATA%\Vanish` and downloads alone.

## NOT TESTED / open
- Code signing (no certificate). SmartScreen may warn.
- installer/uninstaller with the real Start Menu shortcut and HKCU uninstall entry
  (tested only with `-NoShortcuts -NoRegistry` into a temp folder).
- Inno Setup compilation.
- Clean-machine install test.
- Update mechanism and signed update packages.
- Forward-only filter list sources tested online in this session.
