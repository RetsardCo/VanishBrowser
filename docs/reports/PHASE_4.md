# Phase 4 — Product UI and workflows

Status: **IMPLEMENTED; automated checks pass; human visual check NOT TESTED**.

## Implemented (`vanish-ui`, `vanish-app`)
- Session bar: new session, select, close and destroy, destroy all with confirm,
  retry cleanup when a session ends in CleanupFailed.
- Tab strip, omnibox, back / forward / reload / stop.
- Status bar with protection counters, allowlist toggle, settings panel,
  permissions panel, downloads panel with explicit "Save as…", About/Credits.
- Keyboard shortcuts (see UI_UX_SPECIFICATION).
- Native Win32 GDI, dark palette, DPI scaling from the window.

## Evidence
- `cargo build -p vanish-ui` and `cargo build -p vanish-app --lib`: 0 warnings
  (2026-12-21).
- `cargo test -p vanish-ui`: 10 tests pass.
- Download staging is checked by the self-test:
  `stagedInSessionDir=true; state=Complete; size=18`.

## NOT TESTED
- No human has looked at the running UI. Layout, colors, focus behavior,
  keyboard shortcuts and accessibility need a manual review.
- The "Save as…" dialog and permission prompts are not covered by the self-test.
