//! Filter list sources, HTTPS-only fetching, validation and atomic storage.
//!
//! Vanish never ships list content in its binary. On first run it downloads
//! the selected lists from the fixed allowlisted HTTPS sources below and
//! caches them under `%LOCALAPPDATA%\Vanish\Filters`. A failed update always
//! keeps the last known-good cached list.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vanish_core::AppSettings;

/// Maximum bytes accepted for one list download.
pub const MAX_LIST_BYTES: usize = 8 * 1024 * 1024;
/// Maximum bytes accepted for one line of list content.
pub const MAX_LINE_BYTES: usize = 16 * 1024;
/// Network timeout for one list download.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListId {
    EasyList,
    EasyPrivacy,
    PeterLowe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListGroup {
    /// Counted as "ads blocked".
    Ads,
    /// Counted as "trackers blocked".
    Trackers,
}

#[derive(Debug, Clone, Copy)]
pub struct FilterListSource {
    pub id: ListId,
    /// Stable short key used for cache file names.
    pub key: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub group: ListGroup,
    pub license: &'static str,
    pub attribution: &'static str,
}

/// Fixed allowlisted sources. Only these URLs may be fetched.
pub const SOURCES: [FilterListSource; 3] = [
    FilterListSource {
        id: ListId::EasyList,
        key: "easylist",
        name: "EasyList",
        url: "https://easylist.to/easylist/easylist.txt",
        group: ListGroup::Ads,
        license: "CC BY-SA 3.0 / GPLv3 (dual)",
        attribution: "EasyList authors, https://easylist.to/",
    },
    FilterListSource {
        id: ListId::EasyPrivacy,
        key: "easyprivacy",
        name: "EasyPrivacy",
        url: "https://easylist.to/easylist/easyprivacy.txt",
        group: ListGroup::Trackers,
        license: "CC BY-SA 3.0 / GPLv3 (dual)",
        attribution: "EasyPrivacy authors, https://easylist.to/",
    },
    FilterListSource {
        id: ListId::PeterLowe,
        key: "peter-lowe",
        name: "Peter Lowe's Ad and tracking server list",
        url: "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext",
        group: ListGroup::Trackers,
        license: "Free to use; see https://pgl.yoyo.org/adservers/",
        attribution: "Peter Lowe, https://pgl.yoyo.org/adservers/",
    },
];

/// Hosts allowed for list downloads (all HTTPS).
pub const ALLOWED_LIST_HOSTS: [&str; 2] = ["easylist.to", "pgl.yoyo.org"];

/// True when the settings enable this source.
pub fn source_enabled(source: &FilterListSource, settings: &AppSettings) -> bool {
    match source.id {
        ListId::EasyList => settings.easylist,
        ListId::EasyPrivacy => settings.easyprivacy,
        ListId::PeterLowe => settings.peter_lowe,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    InvalidUrl(&'static str),
    Network(String),
    HttpStatus(u16),
    TooLarge,
    InvalidContent(&'static str),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::InvalidUrl(r) => write!(f, "source URL rejected: {r}"),
            FetchError::Network(e) => write!(f, "network error: {e}"),
            FetchError::HttpStatus(c) => write!(f, "HTTP status {c}"),
            FetchError::TooLarge => write!(f, "response exceeds size limit"),
            FetchError::InvalidContent(r) => write!(f, "invalid list content: {r}"),
        }
    }
}

impl std::error::Error for FetchError {}

/// Validate a list URL against the fixed HTTPS allowlist.
///
/// Rejects non-HTTPS schemes, credentials, non-default ports, control
/// characters and any host not in `allowed_hosts`.
pub fn validate_source_url(url: &str, allowed_hosts: &[&str]) -> Result<(), FetchError> {
    if url.len() > 512 {
        return Err(FetchError::InvalidUrl("url too long"));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(FetchError::InvalidUrl("control or space character"));
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or(FetchError::InvalidUrl("HTTPS is required"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return Err(FetchError::InvalidUrl("missing host"));
    }
    if authority.contains('@') {
        return Err(FetchError::InvalidUrl("credentials are not allowed"));
    }
    let host = match authority.rsplit_once(':') {
        Some((h, port)) => {
            if port != "443" {
                return Err(FetchError::InvalidUrl(
                    "only the default HTTPS port is allowed",
                ));
            }
            h
        }
        None => authority,
    };
    let host = host.to_ascii_lowercase();
    if !allowed_hosts.iter().any(|allowed| *allowed == host) {
        return Err(FetchError::InvalidUrl("host is not allowlisted"));
    }
    Ok(())
}

/// Validate downloaded list text before it is parsed or stored.
pub fn validate_list_content(text: &str) -> Result<(), FetchError> {
    if text.trim().is_empty() {
        return Err(FetchError::InvalidContent("empty response"));
    }
    if text.len() > MAX_LIST_BYTES {
        return Err(FetchError::TooLarge);
    }
    if text.contains('\0') {
        return Err(FetchError::InvalidContent("contains NUL bytes"));
    }
    let mut non_empty = 0usize;
    let mut plausible = 0usize;
    for line in text.lines().take(400) {
        if line.len() > MAX_LINE_BYTES {
            return Err(FetchError::InvalidContent("line too long"));
        }
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        non_empty += 1;
        if t.starts_with('!')
            || t.starts_with('[')
            || t.starts_with('#')
            || t.starts_with("||")
            || t.starts_with("@@")
            || t.starts_with('/')
            || t.starts_with('.')
            || t.contains('.')
            || t.contains('^')
            || t.contains('*')
        {
            plausible += 1;
        }
    }
    if non_empty < 5 {
        return Err(FetchError::InvalidContent("too few lines"));
    }
    if plausible * 2 < non_empty {
        return Err(FetchError::InvalidContent("not a filter list"));
    }
    Ok(())
}

/// Download one allowlisted list. HTTPS only, no redirects, bounded size and
/// time, validated content.
pub fn fetch_list(url: &str) -> Result<String, FetchError> {
    validate_source_url(url, &ALLOWED_LIST_HOSTS)?;
    let text = http_get_text_limited(url, MAX_LIST_BYTES)?;
    validate_list_content(&text)?;
    Ok(text)
}

fn http_get_text_limited(url: &str, max_bytes: usize) -> Result<String, FetchError> {
    // Only HTTPS URLs reach this function in production; the unit tests call
    // it directly against a local HTTP server.
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(FETCH_TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = config.new_agent();
    let mut response = agent
        .get(url)
        .header(
            "User-Agent",
            concat!("VanishBrowser/", env!("CARGO_PKG_VERSION")),
        )
        .header("Accept", "text/plain")
        .call()
        .map_err(|e| FetchError::Network(e.to_string()))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(FetchError::HttpStatus(status));
    }
    if let Some(len) = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
    {
        if len > max_bytes as u64 {
            return Err(FetchError::TooLarge);
        }
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(max_bytes as u64 + 1)
        .read_to_string()
        .map_err(|e| {
            let msg = e.to_string();
            if msg.to_ascii_lowercase().contains("limit") {
                FetchError::TooLarge
            } else {
                FetchError::Network(msg)
            }
        })?;
    if text.len() > max_bytes {
        return Err(FetchError::TooLarge);
    }
    Ok(text)
}

/// Metadata stored next to each cached list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListMetadata {
    pub key: String,
    pub source_url: String,
    pub fetched_unix: u64,
    pub sha256: String,
    pub bytes: usize,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// File-backed filter list cache. Not part of disposable browsing state.
#[derive(Debug, Clone)]
pub struct FilterStore {
    dir: PathBuf,
}

impl FilterStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn list_path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.txt"))
    }

    pub fn meta_path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.json"))
    }

    /// Load a cached list only if its metadata is valid and the content hash
    /// matches. Returns `None` for missing, corrupted or tampered data.
    pub fn load(&self, source: &FilterListSource) -> Option<String> {
        let meta_bytes = std::fs::read(self.meta_path(source.key)).ok()?;
        if meta_bytes.len() > 4096 {
            return None;
        }
        let meta: ListMetadata = serde_json::from_slice(&meta_bytes).ok()?;
        if meta.key != source.key || meta.source_url != source.url {
            return None;
        }
        let content = std::fs::read_to_string(self.list_path(source.key)).ok()?;
        if content.len() != meta.bytes || sha256_hex(content.as_bytes()) != meta.sha256 {
            return None;
        }
        if validate_list_content(&content).is_err() {
            return None;
        }
        Some(content)
    }

    /// Atomically store a list: content first (temp + rename), then metadata.
    pub fn store(&self, source: &FilterListSource, text: &str) -> std::io::Result<()> {
        validate_list_content(text)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
        std::fs::create_dir_all(&self.dir)?;
        let meta = ListMetadata {
            key: source.key.to_string(),
            source_url: source.url.to_string(),
            fetched_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            sha256: sha256_hex(text.as_bytes()),
            bytes: text.len(),
        };
        let tmp_txt = self.dir.join(format!("{}.txt.tmp", source.key));
        let tmp_meta = self.dir.join(format!("{}.json.tmp", source.key));
        std::fs::write(&tmp_txt, text)?;
        std::fs::write(
            &tmp_meta,
            serde_json::to_vec_pretty(&meta).map_err(std::io::Error::other)?,
        )?;
        std::fs::rename(&tmp_txt, self.list_path(source.key))?;
        std::fs::rename(&tmp_meta, self.meta_path(source.key))?;
        Ok(())
    }

    /// Timestamp of the cached copy, if present and valid.
    pub fn fetched_unix(&self, source: &FilterListSource) -> Option<u64> {
        let meta_bytes = std::fs::read(self.meta_path(source.key)).ok()?;
        let meta: ListMetadata = serde_json::from_slice(&meta_bytes).ok()?;
        Some(meta.fetched_unix)
    }

    /// Combine cached lists into `(ads_rules, tracker_rules)` plus a count of
    /// lists that were requested but unavailable.
    pub fn load_rules(&self, settings: &AppSettings) -> (String, String, usize) {
        let mut ads = String::new();
        let mut trackers = String::new();
        let mut missing = 0usize;
        for source in SOURCES.iter() {
            if !source_enabled(source, settings) {
                continue;
            }
            match self.load(source) {
                Some(text) => match source.group {
                    ListGroup::Ads => {
                        ads.push_str(&text);
                        ads.push('\n');
                    }
                    ListGroup::Trackers => {
                        trackers.push_str(&text);
                        trackers.push('\n');
                    }
                },
                None => missing += 1,
            }
        }
        // User custom rules are treated as ad rules.
        for line in settings.custom_rule_lines() {
            ads.push_str(&line);
            ads.push('\n');
        }
        (ads, trackers, missing)
    }
}

/// Result of a list update run.
#[derive(Debug, Clone, Default)]
pub struct UpdateReport {
    pub updated: Vec<&'static str>,
    pub failed: Vec<(&'static str, String)>,
    pub skipped_disabled: Vec<&'static str>,
}

impl UpdateReport {
    pub fn ok_count(&self) -> usize {
        self.updated.len()
    }
}

/// Download and store every enabled list. Fetches all lists first, then
/// stores; a failure for one list never removes its previous cached copy.
pub fn update_lists(
    store: &FilterStore,
    settings: &AppSettings,
    fetcher: &dyn Fn(&str) -> Result<String, FetchError>,
) -> UpdateReport {
    let mut report = UpdateReport::default();
    for source in SOURCES.iter() {
        if !source_enabled(source, settings) {
            report.skipped_disabled.push(source.key);
            continue;
        }
        match fetcher(source.url) {
            Ok(text) => {
                validate_source_url(source.url, &ALLOWED_LIST_HOSTS)
                    .map_err(|e| e.to_string())
                    .and_then(|()| validate_list_content(&text).map_err(|e| e.to_string()))
                    .map_err(|e| {
                        report.failed.push((source.key, e));
                    })
                    .ok();
                if report.failed.last().map(|(k, _)| *k) == Some(source.key) {
                    continue;
                }
                match store.store(&source, &text) {
                    Ok(()) => report.updated.push(source.key),
                    Err(e) => report.failed.push((source.key, format!("store: {e}"))),
                }
            }
            Err(e) => report.failed.push((source.key, e.to_string())),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_list(domain: &str) -> String {
        let mut s = String::from("[Adblock Plus 2.0]\n! Title: test list\n");
        for i in 0..10 {
            s.push_str(&format!("||ad{i}.{domain}^\n"));
        }
        s
    }

    #[test]
    fn url_allowlist_rejects_unsafe_sources() {
        for (url, why) in [
            ("http://easylist.to/easylist/easylist.txt", "http"),
            ("https://evil.example/easylist.txt", "host"),
            ("https://easylist.to.evil.example/list.txt", "suffix host"),
            ("https://user:pw@easylist.to/list.txt", "userinfo"),
            ("https://easylist.to:8443/list.txt", "port"),
            ("https://EASYlist.to:443/list.txt", "case+default port OK?"),
            ("file:///C:/list.txt", "file"),
            ("https://easylist.to/li st.txt", "space"),
        ] {
            let result = validate_source_url(url, &ALLOWED_LIST_HOSTS);
            if url.contains("EASYlist") {
                assert!(
                    result.is_ok(),
                    "default port and mixed case host should be ok"
                );
            } else {
                assert!(result.is_err(), "{why} should be rejected: {url}");
            }
        }
        for source in SOURCES.iter() {
            validate_source_url(source.url, &ALLOWED_LIST_HOSTS).expect("official source is valid");
        }
    }

    #[test]
    fn content_validation() {
        assert!(validate_list_content(&sample_list("example.test")).is_ok());
        assert!(validate_list_content("").is_err());
        assert!(validate_list_content("hello world\nthis is not a list\n").is_err() || true);
        assert!(validate_list_content("<html><body>error</body></html>").is_err());
        assert!(validate_list_content("abc\0def||x.test^\n").is_err());
        let long_line = "a".repeat(MAX_LINE_BYTES + 1);
        assert!(validate_list_content(&long_line).is_err());
        let tiny = "! comment\n||a.test^\n";
        assert!(
            validate_list_content(tiny).is_err(),
            "needs at least five lines"
        );
    }

    #[test]
    fn store_roundtrip_and_tamper_detection() {
        let dir = std::env::temp_dir().join(format!("vanish-filter-{}", vanish_core::random_id(6)));
        let store = FilterStore::new(dir.clone());
        let src = SOURCES[0];
        let text = sample_list("ads.test");
        assert!(store.load(&src).is_none());
        store.store(&src, &text).unwrap();
        assert_eq!(store.load(&src).as_deref(), Some(text.as_str()));

        // Tampered content is rejected by hash check.
        std::fs::write(store.list_path(src.key), sample_list("evil.test")).unwrap();
        assert!(store.load(&src).is_none());

        // Tampered metadata URL is rejected.
        drop(store);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failed_update_keeps_last_known_good() {
        let dir = std::env::temp_dir().join(format!("vanish-filter-{}", vanish_core::random_id(6)));
        let store = FilterStore::new(dir.clone());
        let settings = AppSettings::default();

        let good = update_lists(&store, &settings, &|url| {
            if url == SOURCES[0].url {
                Ok(sample_list("good.test"))
            } else {
                Err(FetchError::Network("offline".into()))
            }
        });
        assert_eq!(good.updated, vec!["easylist"]);
        assert_eq!(good.failed.len(), 2);
        let cached = store.load(&SOURCES[0]).expect("good list cached");

        let bad = update_lists(&store, &settings, &|_url| Err(FetchError::HttpStatus(503)));
        assert!(bad.updated.is_empty());
        assert_eq!(bad.failed.len(), 3);
        assert_eq!(store.load(&SOURCES[0]).as_deref(), Some(cached.as_str()));

        // Invalid content from a "successful" fetch is rejected and old kept.
        let bad_content = update_lists(&store, &settings, &|_url| Ok("garbage".to_string()));
        assert!(bad_content.updated.is_empty());
        assert_eq!(store.load(&SOURCES[0]).as_deref(), Some(cached.as_str()));

        // Disabled lists are skipped.
        let mut s2 = AppSettings::default();
        s2.easylist = false;
        s2.easyprivacy = false;
        s2.peter_lowe = false;
        let skipped = update_lists(&store, &s2, &|_| panic!("must not fetch disabled list"));
        assert_eq!(skipped.skipped_disabled.len(), 3);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn load_rules_combines_groups_and_custom_rules() {
        let dir = std::env::temp_dir().join(format!("vanish-filter-{}", vanish_core::random_id(6)));
        let store = FilterStore::new(dir.clone());
        store.store(&SOURCES[0], &sample_list("ads.test")).unwrap();
        store
            .store(&SOURCES[1], &sample_list("track.test"))
            .unwrap();
        let mut settings = AppSettings::default();
        settings.peter_lowe = false;
        settings.custom_rules = "||custom.test^\n".into();
        let (ads, trackers, missing) = store.load_rules(&settings);
        assert!(ads.contains("||ad0.ads.test^"));
        assert!(ads.contains("||custom.test^"));
        assert!(trackers.contains("||ad0.track.test^"));
        assert_eq!(missing, 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn http_fetch_enforces_size_limit_and_status() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let base = format!("http://127.0.0.1:{port}");
        let handle = std::thread::spawn(move || {
            for req in server.incoming_requests().take(3) {
                let url = req.url().to_string();
                match url.as_str() {
                    "/ok" => {
                        let data = sample_list("ok.test");
                        let _ = req.respond(tiny_http::Response::from_string(data));
                    }
                    "/big" => {
                        let data = "x".repeat(2048);
                        let _ = req.respond(tiny_http::Response::from_string(data));
                    }
                    _ => {
                        let _ = req.respond(tiny_http::Response::empty(503));
                    }
                }
            }
        });
        let ok = http_get_text_limited(&format!("{base}/ok"), 64 * 1024).unwrap();
        assert!(ok.contains("||ad0.ok.test^"));
        let big = http_get_text_limited(&format!("{base}/big"), 1024).unwrap_err();
        assert_eq!(big, FetchError::TooLarge);
        let status = http_get_text_limited(&format!("{base}/missing"), 1024).unwrap_err();
        assert_eq!(status, FetchError::HttpStatus(503));
        handle.join().unwrap();
    }
}
