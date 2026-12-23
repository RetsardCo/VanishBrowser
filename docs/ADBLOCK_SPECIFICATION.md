# Ad and Tracker Blocking Specification

## Engine

Evaluate Brave's `adblock` Rust crate (`adblock-rust`) as the first engine. It supports network filtering and cosmetic filtering features, Adblock Plus-style rules, hosts syntax, and selected uBlock Origin syntax extensions.

Do not market it as full uBlock Origin compatibility.

## V1 behavior

- Block network requests matching enabled filter rules.
- Evaluate requests using request URL, top-level document URL, resource type, and party context where available.
- Maintain per-session counters.
- Provide a per-site temporary allowlist toggle.
- Use a bundled baseline list or first-run downloaded lists with clear consent and attribution.
- Keep filter lists and engine data separate from disposable browsing profiles.
- Do not send browsing URLs to any remote filtering service.

## Initial list candidates

- EasyList: advertising filters.
- EasyPrivacy: privacy/tracking filters.
- Peter Lowe's list: tracking/ad server domains.

Before bundling or distributing lists, verify the current source, license/redistribution terms, update policy, and attribution requirements. Do not copy list content into the repository until that review is complete.

## Request evaluation

1. Receive CEF request callback.
2. Identify the session and top-level document context.
3. Map CEF resource type to the filter engine's supported request type.
4. Normalize URL safely; do not strip meaningful query components before matching.
5. Evaluate using the engine.
6. Cancel or continue using the documented CEF callback behavior.
7. Update counters only; avoid retaining URLs.

## Cosmetic filtering

Network blocking is the initial priority. Cosmetic filtering requires injecting styles or scripts at the correct document lifecycle point. It must be separately tested for:
- Main-frame vs subframe behavior.
- Dynamic DOM updates.
- CSP interactions.
- Site breakage.
- Scriptlet safety.
- Performance.

Do not inject arbitrary remote JavaScript. Only use vetted filter-engine output and supported mechanisms.

## List update safety

- HTTPS only.
- Allowlisted source URLs.
- Response size limits.
- Timeouts.
- Validate format and content.
- Atomic update.
- Preserve last-known-good data on failure.
- No execution of list content.
- Record list version and update timestamp, not browsing activity.

## Testing

Use deterministic fixtures for:
- Exact domain block.
- Third-party request block.
- First-party exception.
- Resource-type rule.
- Allowlist override.
- Malformed rule.
- Oversized update response.
- Offline update.
- Redirect and subresource cases.
- Real browser network requests in an integration test.

Measure false positives and page breakage. Provide a way to disable filtering for a site without disabling Chromium security.
