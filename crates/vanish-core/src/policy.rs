//! Navigation policy, omnibox parsing and file-name sanitizing.

use std::fmt::Write as _;

/// Result of interpreting omnibox text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OmniboxResult {
    /// Load this URL.
    Url(String),
    /// Run this text as a web search.
    Search(String),
    /// Reject with a user-visible reason.
    Rejected(&'static str),
}

/// A search engine the user can pick in the address bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchEngine {
    /// Stable key saved in settings.
    pub id: &'static str,
    pub name: &'static str,
    /// Query URL prefix; the percent-encoded query is appended.
    pub query_prefix: &'static str,
}

/// Search engines offered in the address bar.
pub const SEARCH_ENGINES: [SearchEngine; 6] = [
    SearchEngine {
        id: "google",
        name: "Google",
        query_prefix: "https://www.google.com/search?q=",
    },
    SearchEngine {
        id: "duckduckgo",
        name: "DuckDuckGo",
        query_prefix: "https://duckduckgo.com/?q=",
    },
    SearchEngine {
        id: "bing",
        name: "Bing",
        query_prefix: "https://www.bing.com/search?q=",
    },
    SearchEngine {
        id: "brave",
        name: "Brave Search",
        query_prefix: "https://search.brave.com/search?q=",
    },
    SearchEngine {
        id: "startpage",
        name: "Startpage",
        query_prefix: "https://www.startpage.com/sp/search?query=",
    },
    SearchEngine {
        id: "yahoo",
        name: "Yahoo",
        query_prefix: "https://search.yahoo.com/search?p=",
    },
];

/// Default search engine (Google).
pub const DEFAULT_SEARCH_ENGINE: &str = "google";

/// Query URL prefix of the default engine.
pub const SEARCH_URL_PREFIX: &str = "https://www.google.com/search?q=";

/// Look up an engine by its id; unknown ids fall back to the default.
pub fn search_engine_by_id(id: &str) -> &'static SearchEngine {
    SEARCH_ENGINES
        .iter()
        .find(|e| e.id.eq_ignore_ascii_case(id.trim()))
        .unwrap_or(&SEARCH_ENGINES[0])
}

/// Index of an engine id in [`SEARCH_ENGINES`] (default index for unknown).
pub fn search_engine_index(id: &str) -> usize {
    let engine = search_engine_by_id(id);
    SEARCH_ENGINES
        .iter()
        .position(|e| e.id == engine.id)
        .unwrap_or(0)
}

/// Schemes that a top-level navigation may use.
pub fn is_allowed_navigation_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.eq_ignore_ascii_case("about:blank") {
        return true;
    }
    let Some((scheme, rest)) = trimmed.split_once(':') else {
        return false;
    };
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) {
        return false;
    }
    if !rest.starts_with("//") {
        return false;
    }
    let authority = rest[2..].split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    !host.is_empty()
}

/// Percent-encode text for use in a URL query component.
pub fn percent_encode_query(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push('+'),
            _ => {
                let _ = write!(&mut out, "%{b:02X}");
            }
        }
    }
    out
}

/// Interpret text typed in the address bar.
///
/// * Full `http://` / `https://` URLs and `about:blank` load directly.
/// * Other explicit schemes are rejected (file:, javascript:, chrome:, etc.).
/// * Text without spaces that looks like a host (has a dot, is `localhost`,
///   is an IPv4 address or an IPv6 literal) loads as `https://`.
/// * Everything else is a web search.
pub fn resolve_omnibox_input(input: &str) -> OmniboxResult {
    resolve_omnibox_input_with_engine(input, DEFAULT_SEARCH_ENGINE)
}

/// Like [`resolve_omnibox_input`], but web searches go to the chosen engine.
pub fn resolve_omnibox_input_with_engine(input: &str, engine_id: &str) -> OmniboxResult {
    let engine = search_engine_by_id(engine_id);
    let text = input.trim();
    if text.is_empty() {
        return OmniboxResult::Rejected("Enter an address or search");
    }
    if text.eq_ignore_ascii_case("about:blank") {
        return OmniboxResult::Url("about:blank".to_string());
    }
    let explicit_web = text
        .get(..7)
        .map(|p| p.eq_ignore_ascii_case("http://"))
        .unwrap_or(false)
        || text
            .get(..8)
            .map(|p| p.eq_ignore_ascii_case("https://"))
            .unwrap_or(false);
    if explicit_web {
        if is_allowed_navigation_url(text) {
            return OmniboxResult::Url(text.to_string());
        }
        return OmniboxResult::Rejected("Invalid web address");
    }
    // Host names without a scheme, including `host:port` forms.
    if looks_like_host(text) {
        let candidate = format!("https://{text}");
        if is_allowed_navigation_url(&candidate) {
            return OmniboxResult::Url(candidate);
        }
        return OmniboxResult::Rejected("Invalid web address");
    }
    if let Some((scheme, _)) = text.split_once(':') {
        let scheme_ok = scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.');
        if scheme_ok && scheme.len() > 1 {
            let lower = scheme.to_ascii_lowercase();
            if lower == "about" {
                return OmniboxResult::Rejected("Only about:blank is allowed");
            }
            return OmniboxResult::Rejected("Blocked: unsupported address scheme");
        }
    }
    if text.chars().any(|c| c.is_whitespace()) || !text.contains('.') {
        return OmniboxResult::Search(format!(
            "{}{}",
            engine.query_prefix,
            percent_encode_query(text)
        ));
    }
    OmniboxResult::Rejected("Invalid web address")
}

fn looks_like_host(text: &str) -> bool {
    if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let host_port = text.split(['/', '?', '#']).next().unwrap_or("");
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p))
            if !h.ends_with(']') && p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() =>
        {
            (h, Some(p))
        }
        _ => (host_port, None),
    };
    if let Some(p) = port {
        if p.len() > 5
            || p.parse::<u32>()
                .map(|v| v == 0 || v > 65535)
                .unwrap_or(true)
        {
            return false;
        }
    }
    if host.is_empty() {
        return false;
    }
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if host.starts_with('[') && host.ends_with(']') {
        return host.len() > 2;
    }
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return host.split('.').count() == 4 && host.split('.').all(|p| !p.is_empty());
    }
    // Domain name: at least one dot, labels use host characters.
    host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains("..")
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_')
}

/// Extract the lowercase host from an http(s) URL without allocating a full
/// URL parser. Returns `None` for other schemes.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("HTTP://"))
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("HTTPS://"))
        .or_else(|| {
            // Mixed-case schemes: check case-insensitively.
            let (scheme, rest) = url.split_once("://")?;
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
                Some(rest)
            } else {
                None
            }
        })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port
            .split(']')
            .next()
            .unwrap_or("")
            .trim_start_matches('[')
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() { None } else { Some(host) }
}

/// Extract the scheme of a URL in lowercase form.
pub fn scheme_of(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once(':')?;
    if scheme.is_empty()
        || !scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.')
    {
        return None;
    }
    Some(scheme.to_ascii_lowercase())
}

/// Coarse site key for allowlisting and permission prompts: the host.
pub fn site_key(url: &str) -> Option<String> {
    if url.eq_ignore_ascii_case("about:blank") {
        return Some("about:blank".to_string());
    }
    host_of(url)
}

/// Sanitize a suggested download file name for use inside the session staging
/// directory. Never returns a path component that can escape a directory.
pub fn sanitize_filename(suggested: &str) -> String {
    let base = suggested
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(suggested)
        .trim();
    let mut cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    while cleaned.ends_with('.') || cleaned.ends_with(' ') {
        cleaned.pop();
    }
    let stem_upper = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(
        stem_upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        cleaned = "download.bin".to_string();
    } else if reserved {
        cleaned = format!("_{cleaned}");
    }
    if cleaned.chars().count() > 120 {
        let truncated: String = cleaned.chars().take(120).collect();
        cleaned = truncated.trim_end_matches(['.', ' ']).to_string();
        if cleaned.is_empty() {
            cleaned = "download.bin".to_string();
        }
    }
    cleaned
}

/// Make a unique file name within `dir` by appending ` (n)` before the
/// extension. The returned name is always a single path component.
pub fn unique_file_name(dir: &std::path::Path, name: &str) -> String {
    let candidate = sanitize_filename(name);
    if !dir.join(&candidate).exists() {
        return candidate;
    }
    let (stem, ext) = match candidate.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (candidate.clone(), String::new()),
    };
    for n in 1..10_000 {
        let next = format!("{stem} ({n}){ext}");
        if !dir.join(&next).exists() {
            return next;
        }
    }
    format!("{stem} ({}){ext}", random_suffix())
}

fn random_suffix() -> String {
    crate::ids::random_id(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omnibox_urls() {
        assert_eq!(
            resolve_omnibox_input("https://example.com/a?b=1"),
            OmniboxResult::Url("https://example.com/a?b=1".into())
        );
        assert_eq!(
            resolve_omnibox_input("http://127.0.0.1:8080/x"),
            OmniboxResult::Url("http://127.0.0.1:8080/x".into())
        );
        assert_eq!(
            resolve_omnibox_input("example.com"),
            OmniboxResult::Url("https://example.com".into())
        );
        assert_eq!(
            resolve_omnibox_input("localhost:3000"),
            OmniboxResult::Url("https://localhost:3000".into())
        );
        assert_eq!(
            resolve_omnibox_input("about:blank"),
            OmniboxResult::Url("about:blank".into())
        );
    }

    #[test]
    fn omnibox_search() {
        match resolve_omnibox_input("vanish browser privacy") {
            OmniboxResult::Search(u) => {
                assert!(u.starts_with(SEARCH_URL_PREFIX));
                assert!(u.ends_with("vanish+browser+privacy"));
            }
            other => panic!("expected search, got {other:?}"),
        }
    }

    #[test]
    fn omnibox_search_uses_selected_engine() {
        for engine in SEARCH_ENGINES.iter() {
            match resolve_omnibox_input_with_engine("rust browser", engine.id) {
                OmniboxResult::Search(u) => {
                    assert!(u.starts_with(engine.query_prefix), "{}", engine.id);
                    assert!(u.ends_with("rust+browser"));
                }
                other => panic!("expected search for {}, got {other:?}", engine.id),
            }
        }
        // Unknown id falls back to the default engine.
        assert_eq!(
            resolve_omnibox_input_with_engine("privacy", "no-such-engine"),
            resolve_omnibox_input("privacy")
        );
        // URLs are never sent to a search engine.
        assert_eq!(
            resolve_omnibox_input_with_engine("https://example.com/", "bing"),
            OmniboxResult::Url("https://example.com/".into())
        );
        assert_eq!(search_engine_index("google"), 0);
        assert!(SEARCH_ENGINES.iter().any(|e| e.id == "google"));
        assert_eq!(search_engine_by_id("google").name, "Google");
    }

    #[test]
    fn omnibox_rejects_dangerous_schemes() {
        for input in [
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "chrome://settings",
            "edge://version",
            "about:version",
            "data:text/html,<h1>x</h1>",
            "vbscript:msgbox(1)",
            "ms-msdt:/id",
        ] {
            assert!(
                matches!(resolve_omnibox_input(input), OmniboxResult::Rejected(_)),
                "should reject {input}"
            );
        }
    }

    #[test]
    fn navigation_scheme_policy() {
        assert!(is_allowed_navigation_url("https://example.com/"));
        assert!(is_allowed_navigation_url("http://example.com"));
        assert!(is_allowed_navigation_url("about:blank"));
        assert!(!is_allowed_navigation_url("file:///C:/x"));
        assert!(!is_allowed_navigation_url("javascript:alert(1)"));
        assert!(!is_allowed_navigation_url("data:text/html,x"));
        assert!(!is_allowed_navigation_url("https://"));
        assert!(!is_allowed_navigation_url("https:example.com"));
        assert!(!is_allowed_navigation_url("ftp://example.com/file"));
        assert!(!is_allowed_navigation_url("mailto:a@b.c"));
    }

    #[test]
    fn hosts_and_schemes() {
        assert_eq!(
            host_of("https://Example.COM:8443/x"),
            Some("example.com".into())
        );
        assert_eq!(host_of("http://user@host.test/"), Some("host.test".into()));
        assert_eq!(host_of("file:///c:/x"), None);
        assert_eq!(scheme_of("HTTPS://x"), Some("https".into()));
        assert_eq!(scheme_of("nope"), None);
    }

    #[test]
    fn filename_sanitizing_blocks_traversal_and_reserved_names() {
        assert_eq!(sanitize_filename("../../evil.exe"), "evil.exe");
        assert_eq!(
            sanitize_filename("C:\\Windows\\system32\\cmd.exe"),
            "cmd.exe"
        );
        assert_eq!(sanitize_filename("CON"), "_CON");
        assert_eq!(sanitize_filename("nul.txt"), "_nul.txt");
        assert_eq!(sanitize_filename("bad:name?.txt"), "bad_name_.txt");
        assert_eq!(sanitize_filename("trailing. . "), "trailing");
        assert_eq!(sanitize_filename(""), "download.bin");
        assert_eq!(sanitize_filename(".."), "download.bin");
        assert_eq!(sanitize_filename("a\u{0000}b"), "a_b");
        let long = sanitize_filename(&"x".repeat(300));
        assert_eq!(long.chars().count(), 120);
    }
}
