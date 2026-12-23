# Technical References

Use official project documentation and verify it again when selecting exact versions.

## Chromium Embedded Framework

- CEF project: https://github.com/chromiumembedded/cef
- CEF tutorial and architecture: https://chromiumembedded.github.io/cef/tutorial
- CEF general usage: https://chromiumembedded.github.io/cef/general_usage
- CEF architecture: https://chromiumembedded.github.io/cef/architecture
- CEF sandbox setup: https://chromiumembedded.github.io/cef/sandbox_setup
- CEF Rust binding candidate: https://github.com/tauri-apps/cef-rs

## Ad blocking

- Brave adblock-rust repository: https://github.com/brave/adblock-rust
- Rust crate documentation: https://docs.rs/adblock/latest/adblock/

## Chromium security and maintenance

- CEF project notes that Chromium security vulnerabilities are likely to affect applications using the same Chromium version. Track the selected CEF branch and its security updates.
- CEF binary distributions are available separately; compiling Chromium from source is not required for the planned approach.

## Verification notes

- CEF is multi-process and includes runtime DLLs/resources in the application distribution.
- CEF Windows sandbox setup has specific requirements; the current documentation notes changed constraints beginning with M138.
- `adblock-rust` provides network blocking and cosmetic filtering; it should not be represented as full uBlock Origin.
- All exact versions, supported targets, build instructions, and licenses must be checked at implementation time.
