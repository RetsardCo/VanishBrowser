# Phase 3 — Ad and tracker blocking

Status: **PASS for network blocking and allowlist; cosmetic filtering NOT IN SCOPE (V1)**.

## Implemented
- `vanish-filter`: Brave `adblock` engine adapter, EasyList / EasyPrivacy /
  uBlock Origin list fetch over HTTPS (ureq + rustls), atomic list update with
  last-known-good rules, per-session counters.
- `vanish-cef`: request interception calls the engine with URL, first-party
  (top-level) URL and resource type; blocked requests are cancelled.
- Per-session temporary allowlist by host.
- Cosmetic filtering is not enabled in version 1.

## Evidence (self-test, 2026-12-21)
- `adblock engine blocks ad script and tracker pixel while allowing normal script`:
  `page=ad=0;ok=1; adScriptReachedServer=false; trackerPixelReachedServer=false;
  okScriptLoaded=true; adsBlocked=1; trackersBlocked=1`.
- `per-site allowlist lets ads load for that session without changing other
  sessions`: `page=ad=1;ok=1; allowlistSet=true; countersUnchanged=true`.
- `cargo test -p vanish-filter`: 16 tests pass.

## Limitations
- The self-test installs deterministic test rules; real list downloads were not
  tested in this session (`filter.loaded missing_sources="3"` in offline runs).
- EasyList/EasyPrivacy terms: the lists are downloaded at runtime from their
  official sources and are not redistributed in the package. Notices include
  attribution.
