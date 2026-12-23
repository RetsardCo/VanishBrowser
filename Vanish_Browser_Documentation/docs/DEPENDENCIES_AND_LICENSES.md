# Dependencies and License Review

This is an evaluation list, not an approved lockfile. Verify exact versions, licenses, maintenance status, and compatibility before adding dependencies.

| Component | Candidate | Purpose | Required review |
|---|---|---|---|
| Browser runtime | CEF | Chromium embedding | CEF distribution license, Chromium notices, sandbox support, version cadence |
| Rust CEF binding | `cef-rs` | Rust bindings | API maturity, supported CEF version, FFI safety, sandbox bootstrap compatibility |
| Adblock | `adblock` / adblock-rust | Network and cosmetic filtering | MPL-2.0 obligations, feature/API compatibility |
| UI | Select after CEF spike | Native browser chrome | Window embedding, DPI, input, accessibility |
| Windows APIs | Windows Rust bindings or small audited FFI | ACLs, Job Objects, paths | Minimize unsafe surface |
| Installer | Select after packaging prototype | Windows installation | Signing, uninstall behavior, update support |

## Known technical facts to verify at implementation time

- CEF is multi-process and distributes native runtime libraries and resource files.
- CEF security vulnerabilities track the Chromium version it embeds.
- CEF's current Windows sandbox setup has specific requirements; M138+ changed sandbox library build constraints.
- Brave's `adblock` crate is a Rust adblocking engine with network blocking and cosmetic filtering capabilities.

## License and attribution

- Include CEF/Chromium license and third-party notices required by the exact binary distribution.
- Include the adblock crate license and required notices.
- Review filter-list redistribution terms separately from software library licenses.
- Do not assume filter lists have the same license as the engine.
- Provide an About/Credits page and a bundled third-party notices file.
- Maintain a software bill of materials for release artifacts where practical.
