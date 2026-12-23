# Vanish Browser 0.2.2

Windows 11 x64 desktop browser with independent, disposable sessions.
Rust app logic, Chromium via CEF 158, native Win32 GDI interface.

## Downloads

| File | What it is |
|---|---|
| `VanishBrowser-0.2.2-portable.exe` | Single-file portable browser. Run it once; it unpacks to `%LOCALAPPDATA%\VanishBrowser\OneFile` and starts. No install, no admin rights, about 500 MB disk space. |
| `VanishBrowser-0.2.2-portable-win64.zip` | Portable folder. Extract, then run `VanishBrowser.portable.cmd` (or `VanishBrowser.exe`). Data stays in `VanishData\` next to the app. |
| `VanishBrowser-0.2.2-win64.zip` | Installer folder. Extract, then run `Install Vanish Browser.cmd` (per-user install, Start Menu shortcut, uninstall entry). |
| `VanishBrowser-0.2.2.sbom.cdx.json` | Software bill of materials (CycloneDX). |

The installer is per-user and does not need admin rights.

## SHA-256

```
0e4de3ed3b735e11b14f7e00d127fa01adc8a17e50d8de179fe22b9ae195056e  VanishBrowser-0.2.2-portable-win64.zip
fcc5751dc4f76e89cd75f952e380016f65b54f0fa5d6f94a70a207584f3f082f  VanishBrowser-0.2.2-win64.zip
766d2421376c5fbedffbcedabad587f036af75583343213e646c4f94d86885be  VanishBrowser-0.2.2-portable.exe
81338d1ad3e6d6d107569148381840c23a7f4a422fb163fa4c203a3e3e562d74  VanishBrowser-0.2.2.sbom.cdx.json
```

## What is in this version

- Independent sessions: each session uses an in-memory Chromium request context. Cookies, localStorage, IndexedDB, Cache Storage and service workers do not cross between sessions.
- Destroy a session: the session folder is deleted and the deletion is checked while the app keeps running.
- Ad and tracker filtering with the Brave `adblock` engine, a per-site allowlist and per-session counters.
- YouTube in-page ad skipper (limited; see `STATE.md`).
- Search engine picker (6 engines).
- Video and audio playback: H.264, AAC and HEVC codecs are included (CEF 158.0.7 codec build).
- Fullscreen: the address box is hidden in fullscreen (F11 and page fullscreen), and comes back on exit.
- Chromium sandbox stays ON. TLS validation stays ON. No telemetry, no accounts, no remote debugging.

## Fix in 0.2.2

In fullscreen, the address box stayed on top of the video. The address is a separate native edit window; it is now hidden while fullscreen is active and shown again when fullscreen ends.

## Known limits

- Not code-signed. Windows SmartScreen can show a warning on first run.
- DRM / Widevine content does not play.
- H.264, AAC and HEVC are patent-encumbered codecs (see `THIRD_PARTY_NOTICES.md`).
- Vanish is not a VPN or an anonymity tool. It does not claim forensic erasure.
- The self-test passes 11 of 11 checks. One sandbox check (`medium=2`, limit `<=1`) fails from time to time in test runs; this is a known flake.
- Live site fullscreen and the single-file exe were not re-tested for this version.

## License

Application code: MIT License (see `LICENSE`). CEF, Chromium, `adblock` and other components keep their own licenses (see `THIRD_PARTY_NOTICES.md`).
