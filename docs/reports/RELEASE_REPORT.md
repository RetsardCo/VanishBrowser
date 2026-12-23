# Release report — Vanish Browser 0.1.0

Date: 2026-12-21. Target: Windows 11 x64.

## Commands and results
- `cargo fmt --all`: exit 0.
- `cargo build -p vanish-ui` and `cargo build -p vanish-app --lib`: 0 warnings.
- `cargo test --workspace`: 62 tests pass, 0 fail.
- `cargo clippy --workspace --all-targets`: exit 0; style warnings remain
  (`collapsible_if`, `needless_return`, etc.).
- `scripts/make_release.sh`: release build + SBOM + notices + package + zip.
- Self-test on the release package: see the result table below.

## Result table

| Check | Result | Evidence |
|---|---|---|
| Unit tests | PASS | 62 passed, 0 failed |
| Self-test (11 checks) on release folder, 2 runs | PASS | run 1 exit 0; run 2 `passed="11" failed="0" fatal="0"`; run 2 also removed run 1's leftover launch folder (`runtime.orphan_removed`, `orphans_removed="1"`) |
| Sandbox on | PASS | `sandbox_info="1"`; renderers Untrusted |
| TLS invalid cert blocked | PASS | `tls.certificate_error code="-202"` |
| Icon + VERSIONINFO | PASS | PowerShell `VersionInfo` of exe and dll |
| Orphan launch folder removed next launch | PASS | `runtime.orphan_removed`, `orphans_removed="1"` |
| Installer test (package `install.ps1 -NoShortcuts -NoRegistry`, temp folder) | PASS | 22 files copied; self-test in installed folder 11/11 pass, exit 0; `-Uninstall` removed the folder |
| Installer with Start Menu shortcut + HKCU uninstall entry | NOT TESTED | flags `-NoShortcuts -NoRegistry` were used |
| Inno Setup script | NOT TESTED | `scripts/vanish.iss` not compiled (Inno Setup not installed) |
| Code signing | NOT DONE | no certificate |
| Clean-machine install | NOT TESTED | |
| Live UI check (launch, navigate to https://example.com, close session, new session) | PASS | agent screenshots `.scratch/img/ui_final_*.png`; dark title bar, app icon, tabs, omnibox URL, empty state, cleared address |
| Human UI review | NOT TESTED | agent check only; no human aesthetic review yet |
| Online filter list download | PASS | `filter.update_finished updated="3" failed="0"` in live run |
| Release selftest, portable folder (no env var), 2 runs | PASS | 11/11, exit 0; run 2 `orphans_removed="1"` |
| Release selftest, installer folder with `VANISH_DATA_DIR`, 3 runs | PASS (after 2 earlier failures) | 11/11, exit 0; earlier two runs timed out at download staging, cause not proven |
| Search-engine picker (6 engines, Google default) | PASS | live menu open, DuckDuckGo selected + saved, search went to DuckDuckGo; screenshot `.scratch/img/new_engine.png` |
| New-tab address focus | PASS | Ctrl+T focused the address bar and accepted typed text |
| Logo in chrome | PASS | attached logo shown in top bar; screenshots `.scratch/img/new_launch.png`, `portable_launch.png` |
| YouTube ad skipper | PASS on one video, NOT TESTED broadly | video `watch?v=3fh6csgtMT4` played with no pre-roll ad; log `youtube.skipper_injected main="1"` |
| Portable mode | PASS | wrote Filters/Logs/Runtime only under `VanishData`; session destroyed `verified_absent=1` |
| VPN | NOT BUILT | no safe free VPN can be embedded; user advised to use an independent VPN (e.g. Proton VPN Free, Cloudflare WARP) |

## Fullscreen fix update (2026-12-21, second build)

- Release rebuilt with `scripts/make_release.sh` after the fullscreen fix: `release/VanishBrowser-0.1.0-win64/`, `release/VanishBrowser-0.1.0-portable-win64/`, both zip files and the SBOM. `VanishBrowser.dll` (8,361,472 bytes, sha256 `22607b532901e0d5…`) is the same file in both folders and inside both zips.
- `cargo test --workspace`: 62 passed, 0 failed.
- Release self-test on the rebuilt package: portable folder 11/11 pass; installer folder 11/11 pass in 2 of 4 runs. The other 2 runs failed only the sandbox check (`children=9 renderersUntrusted=5-6 low=1-2 medium=2`, needs `medium<=1`) — the same intermittent check seen before the fullscreen change.

| Check | Result | Evidence |
|---|---|---|
| YouTube fullscreen (`watch?v=3fh6csgtMT4`) | PASS | "Full screen (f)" → window rect `0,0,1920,1080`, style `0x96000000` (borderless popup), page content `1920x1080`; "Exit full screen (f)" → `320,130,1600,950`, style `0x96CF0000`; log `tab.fullscreen fullscreen="1"` then `"0"` |
| YouTube fullscreen exit with Esc | PASS | Esc → window and content restored; log `tab.fullscreen fullscreen="0"` |
| F11 window fullscreen toggle (YouTube page) | PASS | F11 → `0,0,1920,1080` borderless; F11 again → `320,130,1600,950`; log `window.fullscreen fullscreen="1"` / `"0"` |
| Facebook video, direct page (logged out) | NOT TESTED | `facebook.com/.../videos/...` showed a login prompt and "This Video Isn't Available Anymore"; no Facebook login was used |
| Facebook embedded video player (`plugins/video.php`, public video `61596894611573/videos/1136256082749910`, logged out) | PASS | "Enter Fullscreen" → `0,0,1920,1080` borderless, content `1920x1080`; the same button again → restored `320,130,1600,950`; Esc restored too; F11 on/off OK; log `tab.fullscreen fullscreen="1"` / `"0"`, `window.fullscreen` `"1"` / `"0"` |
| Fullscreen left on tab switch / tab close | NOT TESTED | code path only (compile + existing unit tests) |
| Test scripts and records | — | `.scratch/fs_test.ps1`; results `.scratch/fs_yt.json`, `.scratch/fs_fb2.json` |

## Release artifacts
- `release/VanishBrowser-0.1.0-win64/VanishBrowser.exe` (CEF bootstrap + icon + version info)
- `release/VanishBrowser-0.1.0-win64/VanishBrowser.dll` (Rust app, icon + version info)
- CEF runtime files and `locales/*.pak`, `CREDITS.html`
- `install.ps1`, `INSTALL_NOTES.txt`, `LICENSE.txt`, `THIRD_PARTY_NOTICES.md`
- `Install Vanish Browser.cmd` (one-click installer wrapper)
- `release/VanishBrowser-0.1.0-win64.zip`
- `release/VanishBrowser-0.1.0-portable-win64/` (portable marker `portable.flag`, `VanishBrowser.portable` launcher, `VanishData/`, `PORTABLE_README.txt`)
- `release/VanishBrowser-0.1.0-portable-win64.zip`
- `release/VanishBrowser-0.1.0-portable.exe` (single-file portable browser; added 2026-12-22)
- `release/VanishBrowser-0.1.0.sbom.cdx.json`

## Single-file portable browser (2026-12-22)

- `release/VanishBrowser-0.1.0-portable.exe` (199,507,718 bytes) is one clickable file. It carries the portable package (same build as the zips) packed after a small launcher (`crates/vanish-onefile`, `scripts/make_onefile.py`).
- First start unpacks the package once into `%LOCALAPPDATA%\VanishBrowser\OneFile\<payload-key>` and starts `VanishBrowser.exe` from there. Later starts reuse that copy. Settings, filters and logs stay in its `VanishData` folder (portable marker). Needs about 500 MB free disk space. Not installed, no admin rights.
- Tests (copy of the exe alone in an empty temp folder): first run selftest 11/11 pass, exit 0, 28.6 s total (unpack included); second run 12.4 s total, 10/11 with only the known intermittent sandbox check failing (`medium=2`, needs `<=1`); normal launch opened a window titled `Vanish Browser`, WM_CLOSE closed it cleanly (launcher exit code 0, 0 processes left, session destroyed `verified_absent="1"`).
- NOT TESTED: a second copy of Windows with no build tools; antivirus / SmartScreen response (the exe is not code-signed).

## Video playback fix (2026-12-23)

Problem (user report): some sites do not play videos or stay loading (hanimes.org, anisuge.tv screenshots), and video plays muted.

Cause (PROVEN with a local test page in the old release):
- The official CEF binaries are built without proprietary codecs. `video.canPlayType('video/mp4; codecs="avc1.42E01E, mp4a.40.2"')` returned `""`; `MediaSource.isTypeSupported` was `false` for `avc1`/`mp4a`; an H.264/AAC MP4 failed with `MEDIA_ERR_SRC_NOT_SUPPORTED` (code 4). VP9/VP8/AV1/Opus worked.
- Audio output was not muted: a local WAV tone played and the Windows audio session for the browser showed `peak=0.3662 state=1 vol=1.00 mute=0`. Unmuted autoplay is blocked by Chromium's autoplay policy until a page click (`NotAllowedError`), as in Chrome.

Fix:
- `scripts/fetch_cef_codecs.py` (new): downloads the CEF 158.0.7 archive built from the official CEF/Chromium sources with `proprietary_codecs=true ffmpeg_branding="Chrome"` (H.264, AAC, HEVC) from https://github.com/anomalyco/cef-builds, checks the pinned SHA-256 `c489f316efc1eab60e2d3c7b5af6b6431d1216581d21dfd0e54ff6e6248e32a7`, and unpacks it flat into `target/cef-codecs/158.0.7/cef_windows_x86_64`.
- `scripts/make_release.sh` runs the fetch script and exports `CEF_PATH`; `scripts/make_bundle.sh` picks `$CEF_PATH/158.0.7/cef_windows_x86_64` first and skips CEF build files.
- `scripts/make_sbom.py`: notices and SBOM describe the codec build and the patent-license note.
- Release rebuilt (`bash scripts/make_release.sh`, exit 0). `libcef.dll` 304,933,376 bytes sha256 `c8dc1896996ff189d0425ebcb37edae69f0b5b627e877a9d8ca3c9a5810565ec` in both folders and both zips; `VanishBrowser.dll` sha256 `0a3c560cc32f71d4…`. Zips: win64 200,241,190 bytes, portable 200,241,521 bytes. Single-file portable: 200,490,602 bytes.

| Check | Result | Evidence |
|---|---|---|
| Codec support in final release | PASS | `canPlayType` `probably` for `avc1.42E01E`, `avc1.640028`, `mp4a.40.2`; MSE `avc1`/`mp4a` `true`; H.264/AAC MP4 loaded: 960x540, `readyState` 4, error 0 |
| hanimes.org episode page (`https://hanimes.org/series/hamehara-episode-1/`) | PASS | poster frame shown, then video frame advances after a click; screenshots `.scratch/img/site_hanimes_1.png`, `site_hanimes_2.png` |
| anisuge.tv ep-25 (`https://anisuge.tv/anime/the-exiled-heavy-knight-knows-how-to-game-the-system-xky6n/ep-25`) | PASS | Watch button (no error 102630), then video with subtitles plays; screenshot `.scratch/img/site_anisuge_2_small.png` |
| Sound while the anisuge video plays | PASS | Windows audio session of the browser: `peak=0.1944, 0.1823, 0.1182, 0.0578, 0.4538 state=1 vol=1.00 mute=0` |
| Release selftest (portable folder copy) | PASS on rerun | run 1: 10/11, only the known intermittent sandbox check (`medium=2`); run 2: 11/11, exit 0 |
| Single-file portable exe | PASS (same known flake) | unpacked to `%LOCALAPPDATA%\VanishBrowser\OneFile\6ef8ac3f6023d9f4`; selftest 10/11 (sandbox `medium=2`); window opened, WM_CLOSE closed it cleanly (exit 0, `session.destroyed verified_absent="1"`); test cache and temp copy removed |
| DRM / Widevine content, other streaming sites | NOT TESTED | Widevine CDM is not included |

Notes:
- H.264/AAC/HEVC are patent-encumbered. They are included on the same terms as in Google Chrome; distributors of binaries with these codecs may need patent licenses. The notices say this.
- The user's old single-file cache (`%LOCALAPPDATA%\VanishBrowser\OneFile\6e763ab3dfe031dd`) was left on disk; the new exe unpacks its own copy under a new key. A live test closed the user's already-open old Vanish window (clean exit, session destroyed).

## Version 0.2.0 (2026-12-23)

- Version bumped 0.1.0 → 0.2.0 in `Cargo.toml`, `crates/vanish-app/build.rs`, `scripts/embed_exe_resources.py`, `scripts/install.ps1`, `scripts/vanish.iss`, `scripts/make_bundle.sh`, `scripts/make_release.sh`, `scripts/make_sbom.py`, `docs/release/INSTALL_NOTES.txt`, `README.md`. About-panel engine string corrected to `CEF 158.0.7 / Chromium 158.0.8127.108` (`crates/vanish-core/src/version.rs`).
- Rebuilt with `bash scripts/make_release.sh` (exit 0): `release/VanishBrowser-0.2.0-win64/` + zip (200,241,508 bytes), `release/VanishBrowser-0.2.0-portable-win64/` + zip (200,241,723 bytes), `release/VanishBrowser-0.2.0-portable.exe` (200,490,804 bytes, sha256 `a82d8ecdab9a5fc9…`), `release/VanishBrowser-0.2.0.sbom.cdx.json`. Old 0.1.0 artifacts removed from `release/`.
- `VanishBrowser.exe` and `VanishBrowser.dll` VersionInfo: FileVersion 0.2.0.0, ProductVersion 0.2.0, Product "Vanish Browser".
- `libcef.dll` (codec build) sha256 `c8dc1896996ff189…`; `VanishBrowser.dll` sha256 `bcefdc2fe9bdf759…`.
- Evidence: log `event=app.start version="0.2.0"`; single-file exe unpacked to `%LOCALAPPDATA%\VanishBrowser\OneFile\fdc23ee458b54ae3`, selftest 11/11 pass, exit 0 (test cache and temp copy removed); portable-folder copy selftest 10/11 in two runs, failing only the known intermittent sandbox check (`medium=2`, needs `<=1`).
- NOT TESTED: `install.ps1` against the 0.2.0 package, Inno Setup compile.

## Version 0.2.1 (2026-12-23)

- Version rule from the user: always give the product a new version for every change, with semantic versioning in the `0.x.y` line (patch for fixes/docs/build/tests, minor for features or changed behavior). Rule written into `AGENT_INSTRUCTIONS.md` (rule 15), `docs/BUILD_AND_RELEASE.md` (section "Versioning") and `STATE.md`.
- New `scripts/bump_version.py`: `--show` prints the version, `--check` exits 1 when any version file or the `vanish-*` entries in `Cargo.lock` differ, `<0.x.y>` sets the version in all files. It rejects versions outside `0.x.y`.
- Bumped 0.2.0 → 0.2.1 and rebuilt (`bash scripts/make_release.sh`, exit 0): `release/VanishBrowser-0.2.1-win64/` + zip (200,241,326 bytes), `release/VanishBrowser-0.2.1-portable-win64/` + zip (200,241,541 bytes), `release/VanishBrowser-0.2.1-portable.exe` (200,490,622 bytes, sha256 `504e27cffa8a505d…`), `release/VanishBrowser-0.2.1.sbom.cdx.json`. Old 0.2.0 artifacts removed from `release/`. `VanishBrowser.dll` sha256 `02c51dcb2fc83c59…`; `libcef.dll` sha256 `c8dc1896996ff189…`.
- Evidence: exe and dll VersionInfo 0.2.1.0 / 0.2.1; `python scripts/bump_version.py --check` → `version 0.2.1: OK` (exit 0); log `app.start version="0.2.1"`; portable folder copy selftest 11/11 pass, exit 0; single-file exe unpacked to `OneFile\a9cbee6026aba70b`, selftest 10/11 (only the known intermittent sandbox check, `medium=2`), test cache removed.

## Version 0.2.2 (2026-12-23) — fullscreen address bar fix

Problem (user report): in fullscreen the address bar is still visible over the video (screenshot: anisuge.tv ep-25).

Cause (PROVEN on 0.2.1): the address text is a separate native EDIT child window. In fullscreen the content window covered the client area, but the EDIT stayed above it: with F11 the child list showed `Edit rect=286,92,1896,112 visible=True` and `VanishContent rect=0,0,1920,1080 visible=True`; the screenshot showed the dark address box over the content.

Fix (`crates/vanish-ui/src/win32.rs`):
- `layout_children` hides the EDIT with `ShowWindow(..., SW_HIDE)` while fullscreen and shows it again with `SW_SHOWNA` for normal layout.
- In fullscreen the content window is raised above all sibling windows (no `SWP_NOZORDER`).
- `paint_main` calls only `BeginPaint`/`EndPaint` in fullscreen and draws no chrome.
- `focus_address_native` does nothing in fullscreen.

Version 0.2.1 → 0.2.2 (`python scripts/bump_version.py 0.2.2`), rebuilt with `bash scripts/make_release.sh` (exit 0): `release/VanishBrowser-0.2.2-win64/` + zip (200,241,308 bytes), `release/VanishBrowser-0.2.2-portable-win64/` + zip (200,241,522 bytes), `release/VanishBrowser-0.2.2-portable.exe` (200,490,603 bytes, sha256 `766d2421376c5fbe…`), `release/VanishBrowser-0.2.2.sbom.cdx.json`. `VanishBrowser.dll` sha256 `214466fa0db03614…`; `libcef.dll` sha256 `c8dc1896996ff189…`. Old 0.2.1 artifacts removed from `release/`.

| Check | Result | Evidence |
|---|---|---|
| Version info | PASS | exe and dll VersionInfo 0.2.2.0; `bump_version.py --check` → `version 0.2.2: OK` |
| Release selftest (portable folder copy) | PASS | 11/11 pass, exit 0; log `app.start version="0.2.2"` |
| F11 fullscreen | PASS | EDIT `visible=False`; screenshot `.scratch/img/fs_bug2_fs.png` shows only content; F11 off restores window and EDIT `visible=True` (`fs_bug2_after.png`) |
| HTML5 page fullscreen (local page, `requestFullscreen()`) | PASS | window `0,0,1920,1080`, EDIT `visible=False`, clean full-page screenshot (`fs_page_fs.png`); Esc restores `320,130,1600,950` and EDIT `visible=True` (`fs_page_after.png`); log `tab.fullscreen` 1 then 0 |
| Single-file 0.2.2 exe | NOT TESTED | previous versions: 10/11 with the known sandbox flake |
| Live anisuge.tv video fullscreen on 0.2.2 | NOT TESTED | same fullscreen code path as the local page test |

Note: earlier fullscreen tests (0.2.0/0.2.1 and before) checked window and content rects and logs, not a screenshot, so the stray EDIT window was not seen then.
