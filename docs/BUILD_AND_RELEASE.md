# Build, Packaging, and Release

## Target

Windows 11 x64, initially. Use a pinned Rust toolchain and a supported Visual Studio C++ toolchain required by the selected CEF binary distribution/binding.

## Phase 0 environment inventory

Record:
- Windows edition/build and architecture.
- Rust and Cargo versions.
- Visual Studio version and installed C++ workload.
- Windows SDK version.
- CMake and Ninja versions.
- Git version.
- CEF branch/version and matching Chromium version.
- Rust CEF binding version/commit.
- Exact build and packaging commands.

Do not assume the installed toolchain is compatible with the chosen CEF release.

## CEF distribution

Prefer official prebuilt CEF binary distributions rather than compiling Chromium from source. Follow the README and packaging layout for the exact CEF distribution. Include all required DLLs, `.pak` files, `.dat` files, locale resources, and other runtime assets. Do not delete files based on guesses.

CEF's Windows sandbox requirements must be satisfied. For current M138+ requirements, verify the documented bootstrap executable approach and compatibility with the Rust integration. A sandbox-disabled build is not releasable.

## Reproducibility

- Pin Rust toolchain in `rust-toolchain.toml`.
- Commit `Cargo.lock` for the application.
- Pin CEF distribution version and checksum.
- Pin filter list source/version metadata.
- Record CMake/toolchain versions.
- Build in clean CI on Windows x64.
- Generate an SBOM where practical.
- Scan dependencies and licenses.

## Versioning

Every change to the product gets a new version. Use `0.x.y`:

- bump `y` (patch) for bug fixes, docs, build or test changes;
- bump `x` (minor) for new features or changed user-visible behavior.

Never reuse an old version for a new build. The version is kept in more than
one file, so change it with the script:

```bash
python scripts/bump_version.py 0.2.1    # updates every file that holds the version
bash scripts/make_release.sh            # rebuilds the release with the new version (updates Cargo.lock)
python scripts/bump_version.py --check  # exit 0 when all files agree
```

The files that carry the version: `Cargo.toml`, `crates/vanish-app/build.rs`
(Windows VERSIONINFO), `scripts/embed_exe_resources.py` (VERSIONINFO of
`VanishBrowser.exe`), `scripts/install.ps1`, `scripts/vanish.iss`,
`scripts/make_bundle.sh`, `scripts/make_release.sh`, `scripts/make_sbom.py`,
`docs/release/INSTALL_NOTES.txt`, `README.md` and `Cargo.lock`. Release files are
named `VanishBrowser-<version>-...`; remove the previous version's files from
`release/` after the new build passes its checks.

## Installer

Installer must:
- Install only required runtime files.
- Create shortcuts only with user consent or standard installer defaults.
- Register uninstall support.
- Remove application binaries on uninstall.
- Not silently delete user-selected downloads.
- Explain that abandoned temporary sessions may be cleaned at startup.
- Avoid persistent browser profiles.
- Be digitally signed for public distribution.

## Updates

- Verify update metadata and package signatures.
- Use HTTPS.
- Prevent downgrade to a known-vulnerable engine without explicit controlled recovery.
- Ship CEF/Chromium security updates promptly.
- Provide a security contact and version information.
- Do not auto-update unsigned binaries.

## Release checklist

- [ ] Sandbox-enabled CEF launch verified.
- [ ] CEF and Chromium versions disclosed.
- [ ] Security regression suite passes.
- [ ] Session isolation suite passes.
- [ ] Cleanup suite passes.
- [ ] Adblock integration tests pass.
- [ ] License notices included.
- [ ] Installer/uninstaller tested.
- [ ] Signature verified on release artifacts.
- [ ] No telemetry/network calls except documented filter-list/update requests.
- [ ] Known limitations documented.
