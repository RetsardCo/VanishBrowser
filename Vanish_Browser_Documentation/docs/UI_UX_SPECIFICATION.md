# UI / UX Specification

## Design direction

- Product name: Vanish Browser.
- Tagline: Nothing stays. Nothing follows.
- Visual style: restrained, minimal, dark.
- Palette: near-black surfaces, white/gray text, violet accent.
- Avoid excessive glow, gradients, or decorative animation.
- Keep status and destructive actions unambiguous.

## Main layout

```text
+--------------------------------------------------------------+
| VANISH       Session A   Session B   + New Session       ⚙  |
+--------------------------------------------------------------+
| [Tab 1] [Tab 2] [+]                                           |
|                                                              |
|  Back  Forward  Reload  [ Search or enter address       ]    |
+--------------------------------------------------------------+
|                                                              |
|                    Browser content                           |
|                                                              |
+--------------------------------------------------------------+
| Protection ON   Ads blocked: 00   Trackers blocked: 00        |
| Session: Temporary                         [Close & Destroy] |
+--------------------------------------------------------------+
```

## Session switcher

Each session card displays:
- Session label (user-editable, not persisted after app exit).
- Number of open tabs.
- Current protection state.
- **Close & Destroy** action.

Do not show full browsing history or URLs in a persistent session dashboard.

## Destructive controls

- “Close tab” must not destroy the session.
- “Close & Destroy” destroys all tabs and data in that session.
- “Destroy All Sessions” is clearly separated and requires confirmation.
- Show a progress state during cleanup.
- Show “Cleanup incomplete” if deletion cannot be verified.

## Navigation and keyboard

Required:
- Address bar focus shortcut.
- New tab.
- Close tab.
- Reload.
- Back/forward.
- Find in page.
- Escape to stop loading.
- Keyboard-accessible tab and session controls.

Define and document exact shortcuts before implementation; avoid conflicts with Windows and common browser conventions.

## Permissions

Camera, microphone, location, notifications, clipboard, and other sensitive permissions should default to ask/deny and remain session-scoped. Permission grants must be removed when the session is destroyed.

## Downloads

Downloads must not silently persist. Show filename, source origin, size when available, and destination selection. Default to a Vanish-managed staging directory. Moving a file to a user-selected permanent location is an explicit user action and must be described as data intentionally retained outside the disposable session.

## Accessibility

- Keyboard-only operation.
- Visible focus states.
- Screen-reader labels for controls.
- High contrast and scalable text.
- Do not use color alone to indicate protection or cleanup status.
