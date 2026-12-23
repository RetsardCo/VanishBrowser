# Open Questions and Required Technical Spikes

These are deliberate unresolved decisions. The implementation agent must investigate and document evidence rather than guessing.

1. **CEF binding:** Does the selected `cef-rs` version support the exact current CEF branch and Windows sandbox bootstrap arrangement?
2. **Sandbox:** For the chosen CEF version, what exact supported executable/bootstrap arrangement enables the Chromium sandbox on Windows? CEF M138+ requirements must be followed.
3. **UI:** Which approach provides the least complexity with correct keyboard focus, DPI, accessibility, and resizing: native child window, CEF Views, or OSR?
4. **Storage:** Can the selected CEF API provide a truly in-memory session for all required storage categories? If not, which per-session disk paths must be created and deleted?
5. **Concurrent sessions:** Can multiple isolated request contexts operate simultaneously in the selected CEF configuration, and what teardown guarantees exist?
6. **Request interception:** Which callback provides URL, resource type, first-party/top-level context, and a safe cancel result?
7. **Cosmetic filtering:** Which CEF document lifecycle callback can support cosmetic filters without unsafe or overly broad script injection?
8. **Process lifecycle:** How should Windows Job Objects interact with CEF's subprocess and orderly shutdown requirements?
9. **Downloads:** Which CEF callbacks allow staging, explicit destination selection, and safe cancellation?
10. **Update strategy:** How will CEF/Chromium security updates be monitored, tested, signed, and delivered?
11. **Filter lists:** Which list sources can be bundled or fetched, and what attribution/redistribution conditions apply?
12. **Installer/signing:** Which installer technology and code-signing workflow fit the release budget?

Each answer must include the official documentation or source reference, chosen option, tradeoffs, and test evidence where applicable.
