//! In-process integration self-test.
//!
//! Run the bundled app with `--vanish-selftest=full --vanish-selftest-report=<path>`.
//! The runner starts a local HTTP server, drives real CEF sessions through the
//! application, and writes a JSON report. It checks:
//!
//!   * session storage isolation (cookies, localStorage, IndexedDB, Cache
//!     Storage, service workers),
//!   * network filtering by the adblock engine, per-session counters and the
//!     per-session allowlist,
//!   * temporary download staging,
//!   * verified session destruction with directory removal,
//!   * that another session keeps working after one is destroyed,
//!   * navigation policy rejection of unsafe schemes,
//!   * sandbox integrity level of CEF child processes,
//!   * blocking of a self-signed TLS certificate (local HTTPS server).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;

use crate::state::{self, AppState, Post, with_state};
use vanish_session::SessionPhase;

// Throwaway self-signed certificate (CN=127.0.0.1, SAN IP 127.0.0.1) used only
// by the local TLS test server. The key protects nothing and the certificate is
// not trusted by any client. Regenerate with the openssl command in STATE.md.
const TEST_TLS_CERT_DER: &[u8] = include_bytes!("../testdata/tls-cert.der");
const TEST_TLS_KEY_DER: &[u8] = include_bytes!("../testdata/tls-key.der");

static SELFTEST_RAN: AtomicBool = AtomicBool::new(false);
static SELFTEST_FAILED: AtomicUsize = AtomicUsize::new(0);

/// (ran, failed_count)
pub fn outcome() -> (bool, usize) {
    (
        SELFTEST_RAN.load(Ordering::SeqCst),
        SELFTEST_FAILED.load(Ordering::SeqCst),
    )
}

// ---------------------------------------------------------------------------
// Test pages
// ---------------------------------------------------------------------------

const PAGE_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>vanish-page</title></head><body>
<h1>vanish test page</h1>
<script>
(async function () {
  try {
    document.cookie = "vanish_test=1; path=/";
    localStorage.setItem("vanish_test", "1");
    await new Promise(function (res, rej) {
      const r = indexedDB.open("vanish_db", 1);
      r.onupgradeneeded = function () { r.result.createObjectStore("s"); };
      r.onsuccess = function () {
        const tx = r.result.transaction("s", "readwrite");
        tx.objectStore("s").put("1", "k");
        tx.oncomplete = function () { r.result.close(); res(); };
        tx.onerror = function () { rej(tx.error); };
      };
      r.onerror = function () { rej(r.error); };
    });
    const c = await caches.open("vanish_cache");
    await c.put("/ok.js", await fetch("/ok.js"));
    await navigator.serviceWorker.register("/sw.js");
    await navigator.serviceWorker.ready;
    await new Promise(function (r) { setTimeout(r, 400); });
    await fetch("/report?key=SESSION&value=ready");
  } catch (e) {
    fetch("/report?key=SESSION&value=error-" + encodeURIComponent(String(e)));
  }
})();
</script></body></html>"#;

const READ_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>vanish-read</title></head><body>
<h1>vanish read page</h1>
<script>
(async function () {
  const out = { cookie: document.cookie, ls: localStorage.getItem("vanish_test"), idb: [], caches: [], sw: 0, probe: "" };
  try { const dbs = await indexedDB.databases(); out.idb = dbs.map(function (d) { return d.name; }); } catch (e) { out.idb_err = String(e); }
  try { out.caches = await caches.keys(); } catch (e) { out.caches_err = String(e); }
  try { const regs = await navigator.serviceWorker.getRegistrations(); out.sw = regs.length; } catch (e) { out.sw_err = String(e); }
  await new Promise(function (r) { setTimeout(r, 800); });
  try { const t = await (await fetch("/sw-probe", { cache: "no-store" })).text(); out.probe = t.trim(); } catch (e) { out.probe = "err"; }
  const tag = new URLSearchParams(location.search).get("tag") || "X";
  fetch("/report?key=READ-" + encodeURIComponent(tag) + "&value=" + encodeURIComponent(JSON.stringify(out)));
})();
</script></body></html>"#;

const ADPAGE_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>vanish-adpage</title>
<script src="/ads/banner.js"></script>
<script src="/ok.js"></script>
</head><body>
<h1>vanish ad page</h1>
<img src="/track/pixel.gif" width="1" height="1">
<script>
window.addEventListener("load", function () {
  setTimeout(function () {
    const k = new URLSearchParams(location.search).get("k") || "1";
    const v = "ad=" + (window.__ad === 1 ? "1" : "0") + ";ok=" + (window.__ok === 1 ? "1" : "0");
    fetch("/report?key=ADPAGE-" + encodeURIComponent(k) + "&value=" + encodeURIComponent(v));
  }, 400);
});
</script>
</body></html>"#;

const SW_JS: &str = r#"self.addEventListener("install", function () { self.skipWaiting(); });
self.addEventListener("activate", function (e) { e.waitUntil(self.clients.claim()); });
self.addEventListener("fetch", function (e) {
  const p = new URL(e.request.url).pathname;
  if (p === "/sw-probe") {
    e.respondWith(new Response("from-sw", { headers: { "Content-Type": "text/plain" } }));
  }
});
"#;

const PIXEL_GIF: [u8; 43] = [
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xff, 0xff, 0xff, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
];

// ---------------------------------------------------------------------------
// Local HTTP server
// ---------------------------------------------------------------------------

#[derive(Default)]
struct TestData {
    requests: Vec<String>,
    reports: HashMap<String, String>,
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                if let (Some(h), Some(l)) = (hi, lo) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(url_decode(k), url_decode(v));
        }
    }
    map
}

fn respond_text(request: tiny_http::Request, body: &str, content_type: &str) {
    let header = tiny_http::Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes())
        .expect("static header");
    let response = tiny_http::Response::from_string(body).with_header(header);
    let _ = request.respond(response);
}

fn handle_http(request: tiny_http::Request, data: &Arc<Mutex<TestData>>) {
    let url = request.url().to_string();
    let (path, query) = match url.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (url.clone(), String::new()),
    };
    if let Ok(mut guard) = data.lock() {
        if guard.requests.len() < 5000 {
            guard.requests.push(path.clone());
        }
    }
    match path.as_str() {
        "/page" => respond_text(request, PAGE_HTML, "text/html; charset=utf-8"),
        "/read" => respond_text(request, READ_HTML, "text/html; charset=utf-8"),
        "/adpage" => respond_text(request, ADPAGE_HTML, "text/html; charset=utf-8"),
        "/sw.js" => respond_text(request, SW_JS, "application/javascript"),
        "/ok.js" => respond_text(request, "window.__ok = 1;", "application/javascript"),
        "/ads/banner.js" => respond_text(request, "window.__ad = 1;", "application/javascript"),
        "/track/pixel.gif" => {
            let header = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"image/gif"[..])
                .expect("static header");
            let response = tiny_http::Response::from_data(PIXEL_GIF.to_vec())
                .with_header(header)
                .with_status_code(200);
            let _ = request.respond(response);
        }
        "/sw-probe" => respond_text(request, "from-network", "text/plain"),
        "/download" => {
            let h1 = tiny_http::Header::from_bytes(
                &b"Content-Type"[..],
                &b"application/octet-stream"[..],
            )
            .expect("static header");
            let h2 = tiny_http::Header::from_bytes(
                &b"Content-Disposition"[..],
                &b"attachment; filename=\"vanish-download-test.txt\""[..],
            )
            .expect("static header");
            let response = tiny_http::Response::from_data(b"vanish-download-ok".to_vec())
                .with_header(h1)
                .with_header(h2);
            let _ = request.respond(response);
        }
        "/report" => {
            let q = parse_query(&query);
            if let (Some(k), Some(v)) = (q.get("key"), q.get("value")) {
                if let Ok(mut guard) = data.lock() {
                    guard.reports.insert(k.clone(), v.clone());
                }
            }
            respond_text(request, "ok", "text/plain");
        }
        _ => {
            let response = tiny_http::Response::from_string("not found").with_status_code(404);
            let _ = request.respond(response);
        }
    }
}

// ---------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------

struct TestResult {
    name: String,
    passed: bool,
    detail: String,
}

pub struct Runner {
    /// True while the runner is in control.
    pub active: bool,
    mode: String,
    report_path: PathBuf,
    step: usize,
    step_started: Instant,
    started_unix: u64,
    started: Instant,
    results: Vec<TestResult>,
    base: String,
    data: Arc<Mutex<TestData>>,
    stop: Arc<AtomicBool>,
    session_a: Option<String>,
    session_b: Option<String>,
    a_dir: Option<PathBuf>,
    marker: usize,
    allow_ads: u64,
    allow_trackers: u64,
    allowlisted_active: bool,
    tls_port: Option<u16>,
    tls_attempts: Option<Arc<AtomicUsize>>,
    finished: bool,
}

/// Start a local HTTPS server with a self-signed certificate. Returns the port
/// and a counter of accepted TCP connections (TLS handshake attempts).
// The ring provider is enough for a local ECDSA/RSA self-signed handshake test.
#[allow(deprecated)]
fn start_tls_server(stop: Arc<AtomicBool>) -> Option<(u16, Arc<AtomicUsize>)> {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    let cert = CertificateDer::from(TEST_TLS_CERT_DER.to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(TEST_TLS_KEY_DER.to_vec()));
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .ok()?
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .ok()?;
    let config = Arc::new(config);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    let attempts = Arc::new(AtomicUsize::new(0));
    let counter = attempts.clone();
    std::thread::spawn(move || {
        let _ = listener.set_nonblocking(true);
        while !stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    counter.fetch_add(1, Ordering::SeqCst);
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));
                    let cfg = config.clone();
                    std::thread::spawn(move || {
                        if let Ok(mut conn) = rustls::ServerConnection::new(cfg) {
                            // The client must reject the certificate here.
                            let _ = conn.complete_io(&mut stream);
                        }
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => break,
            }
        }
    });
    Some((port, attempts))
}

const STEP_TIMEOUT: Duration = Duration::from_secs(30);

impl Runner {
    pub fn new(mode: String, report_path: PathBuf) -> Self {
        Self {
            active: true,
            mode,
            report_path,
            step: 0,
            step_started: Instant::now(),
            started_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            started: Instant::now(),
            results: Vec::new(),
            base: String::new(),
            data: Arc::new(Mutex::new(TestData::default())),
            stop: Arc::new(AtomicBool::new(false)),
            session_a: None,
            session_b: None,
            a_dir: None,
            marker: 0,
            allow_ads: 0,
            allow_trackers: 0,
            allowlisted_active: false,
            tls_port: None,
            tls_attempts: None,
            finished: false,
        }
    }

    fn record(&mut self, name: &str, passed: bool, detail: impl Into<String>) {
        let detail = detail.into();
        vanish_core::log::event(
            "selftest.check",
            &[
                ("name", name),
                ("passed", if passed { "1" } else { "0" }),
                ("detail", &detail),
            ],
        );
        self.results.push(TestResult {
            name: name.to_string(),
            passed,
            detail,
        });
    }

    fn report(&self, key: &str) -> Option<String> {
        self.data
            .lock()
            .ok()
            .and_then(|d| d.reports.get(key).cloned())
    }

    fn requests_since(&self, marker: usize) -> Vec<String> {
        self.data
            .lock()
            .map(|d| d.requests.iter().skip(marker).cloned().collect())
            .unwrap_or_default()
    }

    fn request_count(&self) -> usize {
        self.data.lock().map(|d| d.requests.len()).unwrap_or(0)
    }

    fn go(&mut self, step: usize) {
        self.step = step;
        self.step_started = Instant::now();
    }

    fn timed_out(&self) -> bool {
        self.step_started.elapsed() > STEP_TIMEOUT
    }

    fn timeout_fail(&mut self, what: &str) {
        self.record(
            what,
            false,
            format!(
                "timed out after {}s at step {}",
                STEP_TIMEOUT.as_secs(),
                self.step
            ),
        );
    }

    fn navigate_session(
        &mut self,
        st: &mut AppState,
        session_id: &str,
        url: &str,
        post: &mut Post,
    ) {
        if let Some(idx) = st.sessions.iter().position(|s| s.paths.id == session_id) {
            st.active = Some(idx);
            st.navigate_active(url, post);
        }
    }

    /// One pass of the test state machine. Runs with the state lock held.
    pub fn poll(&mut self, st: &mut AppState, post: &mut Post) {
        if self.finished {
            return;
        }
        loop {
            let progressed = self.poll_once(st, post);
            if !progressed || self.finished {
                break;
            }
        }
    }

    fn poll_once(&mut self, st: &mut AppState, post: &mut Post) -> bool {
        match self.step {
            0 => {
                // Wait for Session A to be active with a live browser.
                let sid = self.session_a.clone().unwrap_or_default();
                let ready = st.sessions.iter().any(|s| {
                    s.paths.id == sid
                        && s.machine.phase() == SessionPhase::Active
                        && s.tabs.first().map(|t| t.browser.is_some()).unwrap_or(false)
                });
                if ready {
                    let base = self.base.clone();
                    self.navigate_session(st, &sid, &format!("{base}/page?tag=A"), post);
                    self.go(1);
                    return false;
                }
                if self.timed_out() {
                    self.timeout_fail("session A becomes active");
                    self.finish(st, post, true);
                }
                false
            }
            1 => {
                if let Some(v) = self.report("SESSION") {
                    let ok = v == "ready";
                    self.record(
                        "session A stores cookie, localStorage, IndexedDB, Cache Storage and service worker",
                        ok,
                        format!("page reported: {v}"),
                    );
                    let sid = self.session_a.clone().unwrap_or_default();
                    let base = self.base.clone();
                    self.navigate_session(st, &sid, &format!("{base}/read?tag=A"), post);
                    self.go(2);
                    return !ok;
                }
                if self.timed_out() {
                    self.timeout_fail("session A storage setup");
                    self.finish(st, post, true);
                }
                false
            }
            2 => {
                if let Some(v) = self.report("READ-A") {
                    let parsed: serde_json::Value = serde_json::from_str(&v).unwrap_or(json!({}));
                    let cookie_ok = parsed["cookie"]
                        .as_str()
                        .unwrap_or("")
                        .contains("vanish_test=1");
                    let ls_ok = parsed["ls"].as_str() == Some("1");
                    let idb_ok = parsed["idb"]
                        .as_array()
                        .map(|a| a.iter().any(|x| x.as_str() == Some("vanish_db")))
                        .unwrap_or(false);
                    let cache_ok = parsed["caches"]
                        .as_array()
                        .map(|a| a.iter().any(|x| x.as_str() == Some("vanish_cache")))
                        .unwrap_or(false);
                    let sw_ok = parsed["sw"].as_u64().unwrap_or(0) >= 1;
                    let probe_ok = parsed["probe"].as_str() == Some("from-sw");
                    let all = cookie_ok && ls_ok && idb_ok && cache_ok && sw_ok && probe_ok;
                    self.record(
                        "session A reads back its own storage (cookie, localStorage, IndexedDB, Cache Storage, service worker)",
                        all,
                        format!(
                            "cookie={cookie_ok} localStorage={ls_ok} indexedDB={idb_ok} cache={cache_ok} serviceWorker={sw_ok} swFetch={probe_ok}"
                        ),
                    );
                    // Create Session B.
                    st.new_session(post, false);
                    let b_id = st.sessions.last().map(|s| s.paths.id.clone());
                    self.session_b = b_id;
                    self.go(3);
                    return false;
                }
                if self.timed_out() {
                    self.timeout_fail("session A storage read-back");
                    self.finish(st, post, true);
                }
                false
            }
            3 => {
                let sid = self.session_b.clone().unwrap_or_default();
                let ready = st.sessions.iter().any(|s| {
                    s.paths.id == sid
                        && s.machine.phase() == SessionPhase::Active
                        && s.tabs.first().map(|t| t.browser.is_some()).unwrap_or(false)
                });
                if ready {
                    let base = self.base.clone();
                    self.navigate_session(st, &sid, &format!("{base}/read?tag=B"), post);
                    self.go(4);
                } else if self.timed_out() {
                    self.timeout_fail("session B becomes active");
                    self.finish(st, post, true);
                }
                false
            }
            4 => {
                if let Some(v) = self.report("READ-B") {
                    let parsed: serde_json::Value = serde_json::from_str(&v).unwrap_or(json!({}));
                    let cookie_ok = parsed["cookie"].as_str().unwrap_or("").is_empty();
                    let ls_ok = parsed["ls"].is_null();
                    let idb_ok = parsed["idb"]
                        .as_array()
                        .map(|a| a.is_empty())
                        .unwrap_or(false);
                    let cache_ok = parsed["caches"]
                        .as_array()
                        .map(|a| a.is_empty())
                        .unwrap_or(false);
                    let sw_ok = parsed["sw"].as_u64().unwrap_or(1) == 0;
                    let probe_ok = parsed["probe"].as_str() == Some("from-network");
                    let all = cookie_ok && ls_ok && idb_ok && cache_ok && sw_ok && probe_ok;
                    self.record(
                        "session B cannot see session A storage (cookie, localStorage, IndexedDB, Cache Storage, service worker)",
                        all,
                        format!(
                            "cookieEmpty={cookie_ok} localStorageEmpty={ls_ok} indexedDBEmpty={idb_ok} cacheEmpty={cache_ok} serviceWorkerEmpty={sw_ok} networkFetch={probe_ok}"
                        ),
                    );
                    // Sandbox integrity of direct CEF children. Proven by
                    // process command lines: renderer processes are
                    // `--type=renderer` and run at Untrusted; `--type=gpu-process`
                    // runs at Low; the only Medium child is the network service
                    // (`--utility-sub-type=network.mojom.NetworkService
                    // --service-sandbox-type=none`), which Chromium leaves
                    // unsandboxed on Windows by default. No child may run above
                    // Medium, and renderer processes must be Untrusted.
                    let children = vanish_platform::direct_children(std::process::id());
                    let level = |c: &vanish_platform::ChildProcessInfo| {
                        c.integrity_level.clone().unwrap_or_default()
                    };
                    let untrusted = children.iter().filter(|c| level(c) == "Untrusted").count();
                    let low = children.iter().filter(|c| level(c) == "Low").count();
                    let medium = children.iter().filter(|c| level(c) == "Medium").count();
                    let high_or_unknown = children.len() - untrusted - low - medium;
                    let sandbox_ok = untrusted >= 1 && medium <= 1 && high_or_unknown == 0;
                    self.record(
                        "CEF child processes run in the Chromium sandbox (renderers Untrusted, none above Medium)",
                        sandbox_ok,
                        format!(
                            "children={} renderersUntrusted={untrusted} low={low} medium={medium} highOrUnknown={high_or_unknown}",
                            children.len()
                        ),
                    );
                    // Ad blocking test in session B.
                    self.marker = self.request_count();
                    let sid = self.session_b.clone().unwrap_or_default();
                    let base = self.base.clone();
                    self.navigate_session(st, &sid, &format!("{base}/adpage?k=1"), post);
                    self.go(5);
                    return false;
                }
                if self.timed_out() {
                    self.timeout_fail("session B isolation read-back");
                    self.finish(st, post, true);
                }
                false
            }
            5 => {
                if let Some(v) = self.report("ADPAGE-1") {
                    let seen = self.requests_since(self.marker);
                    let ad_requested = seen.iter().any(|p| p == "/ads/banner.js");
                    let pixel_requested = seen.iter().any(|p| p == "/track/pixel.gif");
                    let ok_requested = seen.iter().any(|p| p == "/ok.js");
                    let page_ok = v == "ad=0;ok=1";
                    let sid = self.session_b.clone().unwrap_or_default();
                    let (ads, trackers, session_id) =
                        match st.sessions.iter().find(|s| s.paths.id == sid) {
                            Some(s) => (
                                s.shared.ads_blocked.load(Ordering::Relaxed),
                                s.shared.trackers_blocked.load(Ordering::Relaxed),
                                sid,
                            ),
                            None => (0, 0, sid),
                        };
                    let counters_ok = ads >= 1 && trackers >= 1;
                    let all =
                        page_ok && !ad_requested && !pixel_requested && ok_requested && counters_ok;
                    self.record(
                        "adblock engine blocks ad script and tracker pixel while allowing normal script",
                        all,
                        format!(
                            "page={v}; adScriptReachedServer={ad_requested}; trackerPixelReachedServer={pixel_requested}; okScriptLoaded={ok_requested}; adsBlocked={ads}; trackersBlocked={trackers}"
                        ),
                    );
                    // Allowlist the site for session B and reload.
                    let allowlisted =
                        if let Some(s) = st.sessions.iter().find(|s| s.paths.id == session_id) {
                            s.shared
                                .allowlist
                                .lock()
                                .map(|mut a| {
                                    a.insert("127.0.0.1".to_string());
                                })
                                .is_ok()
                        } else {
                            false
                        };
                    self.markers_allowlisted(ads, trackers, allowlisted);
                    let base = self.base.clone();
                    self.navigate_session(st, &session_id, &format!("{base}/adpage?k=2"), post);
                    self.go(6);
                    return false;
                }
                if self.timed_out() {
                    self.timeout_fail("adblock request check");
                    self.finish(st, post, true);
                }
                false
            }
            6 => {
                if let Some(v) = self.report("ADPAGE-2") {
                    let sid = self.session_b.clone().unwrap_or_default();
                    let (ads, trackers, unchanged) =
                        match st.sessions.iter().find(|s| s.paths.id == sid) {
                            Some(s) => {
                                let a = s.shared.ads_blocked.load(Ordering::Relaxed);
                                let t = s.shared.trackers_blocked.load(Ordering::Relaxed);
                                (a, t, a == self.allow_ads && t == self.allow_trackers)
                            }
                            None => (0, 0, false),
                        };
                    let allow_worked = self.allowlisted_active && unchanged;
                    let all = v == "ad=1;ok=1" && allow_worked;
                    self.record(
                        "per-site allowlist lets ads load for that session without changing other sessions",
                        all,
                        format!(
                            "page={v}; allowlistSet={}; countersUnchanged={unchanged}; adsBlocked={ads}; trackersBlocked={trackers}",
                            self.allowlisted_active
                        ),
                    );
                    // Remove the allowlist entry again.
                    if let Some(s) = st.sessions.iter().find(|s| s.paths.id == sid) {
                        if let Ok(mut a) = s.shared.allowlist.lock() {
                            a.remove("127.0.0.1");
                        }
                    }
                    // Download test.
                    let base = self.base.clone();
                    self.navigate_session(st, &sid, &format!("{base}/download"), post);
                    self.go(7);
                    return false;
                }
                if self.timed_out() {
                    self.timeout_fail("allowlist check");
                    self.finish(st, post, true);
                }
                false
            }
            7 => {
                let sid = self.session_b.clone().unwrap_or_default();
                let found = st
                    .sessions
                    .iter()
                    .find(|s| s.paths.id == sid)
                    .and_then(|s| {
                        let d = s
                            .downloads
                            .iter()
                            .find(|d| d.name.contains("vanish-download-test"))?;
                        Some((d.state, d.staged.clone(), s.paths.staging_dir.clone()))
                    });
                if let Some((dstate, staged, staging)) = found {
                    let t_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0)
                        .to_string();
                    vanish_core::log::event(
                        "diag.step7.tick",
                        &[("t_ms", &t_ms), ("state", &format!("{dstate:?}"))],
                    );
                    if dstate == crate::state::DownloadState::Complete {
                        let file_ok = staged
                            .as_ref()
                            .map(|p| {
                                vanish_core::paths::path_is_within(&staging, p)
                                    && std::fs::read_to_string(p)
                                        .map(|t| t == "vanish-download-ok")
                                        .unwrap_or(false)
                            })
                            .unwrap_or(false);
                        self.record(
                            "download is staged inside the session folder with its content intact",
                            file_ok,
                            format!(
                                "stagedInSessionDir={file_ok}; state={dstate:?}; size={}",
                                staged
                                    .as_ref()
                                    .and_then(|p| std::fs::metadata(p).ok())
                                    .map(|m| m.len())
                                    .unwrap_or(0)
                            ),
                        );
                        self.step = 8;
                        self.step_started = Instant::now();
                        return true;
                    }
                } else if let Some((dstate, _, _)) = st
                    .sessions
                    .iter()
                    .find(|s| s.paths.id == sid)
                    .and_then(|s| {
                        s.downloads
                            .first()
                            .map(|d| (d.state, d.staged.clone(), s.paths.staging_dir.clone()))
                    })
                {
                    if matches!(
                        dstate,
                        crate::state::DownloadState::Canceled
                            | crate::state::DownloadState::Interrupted
                    ) {
                        self.record(
                            "download is staged inside the session folder with its content intact",
                            false,
                            format!("download ended as {dstate:?}"),
                        );
                        self.step = 8;
                        return true;
                    }
                }
                if self.timed_out() {
                    let t_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0)
                        .to_string();
                    vanish_core::log::event("diag.step7.timeout", &[("t_ms", &t_ms)]);
                    self.timeout_fail("download staging");
                    self.finish(st, post, true);
                }
                false
            }
            8 => {
                // Destroy session A (select it first).
                let Some(sid) = self.session_a.clone() else {
                    self.finish(st, post, true);
                    return false;
                };
                let Some(idx) = st.sessions.iter().position(|s| s.paths.id == sid) else {
                    self.record(
                        "destroy session A deletes its folder and keeps session B working",
                        false,
                        "session A missing before destroy",
                    );
                    self.finish(st, post, true);
                    return false;
                };
                self.a_dir = Some(st.sessions[idx].paths.dir.clone());
                st.active = Some(idx);
                st.destroy_active_session(post);
                self.go(9);
                false
            }
            9 => {
                let sid = self.session_a.clone().unwrap_or_default();
                let b_sid = self.session_b.clone().unwrap_or_default();
                let a_state = st
                    .sessions
                    .iter()
                    .find(|s| s.paths.id == sid)
                    .map(|s| (s.machine.phase(), s.cleanup_error.clone()));
                let a_dir_gone = self.a_dir.as_ref().map(|d| !d.exists()).unwrap_or(false);
                let b_alive = st
                    .sessions
                    .iter()
                    .any(|s| s.paths.id == b_sid && s.machine.phase() == SessionPhase::Active);
                if a_state.is_none() && a_dir_gone {
                    self.record(
                        "destroy session A deletes its folder (verified) and keeps session B working",
                        b_alive,
                        format!("sessionADirRemoved={a_dir_gone}; sessionBStillActive={b_alive}"),
                    );
                    let base = self.base.clone();
                    self.navigate_session(st, &b_sid, &format!("{base}/read?tag=B2"), post);
                    self.go(10);
                    return false;
                }
                if let Some((SessionPhase::CleanupFailed, err)) = &a_state {
                    let detail = format!("cleanup failed: {}", err.clone().unwrap_or_default());
                    self.record(
                        "destroy session A deletes its folder (verified) and keeps session B working",
                        false,
                        detail,
                    );
                    self.finish(st, post, true);
                    return false;
                }
                if self.timed_out() {
                    self.timeout_fail("session A destruction");
                    self.finish(st, post, true);
                }
                false
            }
            10 => {
                if let Some(v) = self.report("READ-B2") {
                    let parsed: serde_json::Value = serde_json::from_str(&v).unwrap_or(json!({}));
                    let cookie_ok = parsed["cookie"].as_str().unwrap_or("").is_empty();
                    let ls_ok = parsed["ls"].is_null();
                    let sw_ok = parsed["sw"].as_u64().unwrap_or(1) == 0;
                    let b_ok = cookie_ok && ls_ok && sw_ok;
                    self.record(
                        "session B still has no session A data after session A is destroyed",
                        b_ok,
                        format!("cookieEmpty={cookie_ok} localStorageEmpty={ls_ok} serviceWorkerEmpty={sw_ok}"),
                    );
                    // Navigation policy: unsafe schemes are rejected in the omnibox.
                    st.on_address_submit("javascript:alert(1)".to_string(), post);
                    let rej_js = st.status_text.clone();
                    st.on_address_submit("file:///C:/Windows/win.ini".to_string(), post);
                    let rej_file = st.status_text.clone();
                    let sid = self.session_b.clone().unwrap_or_default();
                    let current_url = st
                        .sessions
                        .iter()
                        .find(|s| s.paths.id == sid)
                        .and_then(|s| s.tabs.first())
                        .map(|t| t.url.clone())
                        .unwrap_or_default();
                    let stayed = current_url.starts_with(&self.base);
                    let all = rej_js.to_lowercase().contains("blocked")
                        && rej_file.to_lowercase().contains("blocked")
                        && stayed;
                    self.record(
                        "navigation policy rejects javascript: and file: addresses",
                        all,
                        format!("javascriptRejected='{rej_js}'; fileRejected='{rej_file}'; pageUnchanged={stayed}"),
                    );
                    // TLS: a self-signed certificate from the local HTTPS server
                    // must be rejected.
                    if let Some(port) = self.tls_port {
                        let sid = self.session_b.clone().unwrap_or_default();
                        self.navigate_session(
                            st,
                            &sid,
                            &format!("https://127.0.0.1:{port}/"),
                            post,
                        );
                        self.go(11);
                    } else {
                        self.record(
                            "TLS: self-signed certificate is rejected and the page stays blocked",
                            false,
                            "local TLS test server did not start",
                        );
                        self.finish(st, post, false);
                    }
                    return false;
                }
                if self.timed_out() {
                    self.timeout_fail("session B after destroy");
                    self.finish(st, post, true);
                }
                false
            }
            11 => {
                let sid = self.session_b.clone().unwrap_or_default();
                let tab = st
                    .sessions
                    .iter()
                    .find(|s| s.paths.id == sid)
                    .and_then(|s| s.tabs.get(s.active_tab));
                let error_shown = tab
                    .and_then(|t| t.error.as_deref())
                    .map(|e| e.contains("security certificate"))
                    .unwrap_or(false);
                let cert_title = tab.map(|t| t.title == "Certificate error").unwrap_or(false);
                let status_blocked = st
                    .status_text
                    .to_lowercase()
                    .contains("blocked: certificate error");
                let attempts = self
                    .tls_attempts
                    .as_ref()
                    .map(|a| a.load(Ordering::SeqCst))
                    .unwrap_or(0);
                if error_shown && cert_title && status_blocked && attempts >= 1 {
                    self.record(
                        "TLS: self-signed certificate is rejected and the page stays blocked",
                        true,
                        format!(
                            "tlsConnections={attempts}; certErrorShown=true; statusBlocked=true"
                        ),
                    );
                    self.finish(st, post, false);
                    return false;
                }
                if self.timed_out() {
                    self.record(
                        "TLS: self-signed certificate is rejected and the page stays blocked",
                        false,
                        format!("tlsConnections={attempts}; certErrorShown={error_shown}; certTitle={cert_title}; statusBlocked={status_blocked}"),
                    );
                    self.finish(st, post, true);
                }
                false
            }
            _ => {
                self.finish(st, post, false);
                false
            }
        }
    }

    fn markers_allowlisted(&mut self, ads: u64, trackers: u64, allowlisted: bool) {
        self.allow_ads = ads;
        self.allow_trackers = trackers;
        self.allowlisted_active = allowlisted;
    }

    fn finish(&mut self, st: &mut AppState, post: &mut Post, fatal: bool) {
        if self.finished {
            return;
        }
        self.finished = true;
        self.active = false;
        self.stop.store(true, Ordering::SeqCst);
        let passed = self.results.iter().filter(|r| r.passed).count();
        let failed = self.results.len() - passed;
        SELFTEST_RAN.store(true, Ordering::SeqCst);
        SELFTEST_FAILED.store(failed, Ordering::SeqCst);
        let duration_ms = self.started.elapsed().as_millis() as u64;
        let tests: Vec<serde_json::Value> = self
            .results
            .iter()
            .map(|r| json!({"name": r.name, "passed": r.passed, "detail": r.detail}))
            .collect();
        let report = json!({
            "mode": self.mode,
            "started_unix": self.started_unix,
            "duration_ms": duration_ms,
            "passed": passed,
            "failed": failed,
            "fatal": fatal,
            "tests": tests,
            "request_paths": self.requests_since(0),
        });
        if let Some(parent) = self.report_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let text = serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string());
        if std::fs::write(&self.report_path, text).is_err() {
            vanish_core::log::event("selftest.report_write_failed", &[]);
        }
        vanish_core::log::event(
            "selftest.finished",
            &[
                ("passed", &passed.to_string()),
                ("failed", &failed.to_string()),
                ("fatal", if fatal { "1" } else { "0" }),
            ],
        );
        // Exiting through the normal path also tests cleanup on exit.
        st.request_exit(post);
    }
}

pub fn begin(st: &mut AppState, post: &mut Post) {
    let Some(mut runner) = st.selftest.take() else {
        return;
    };
    SELFTEST_RAN.store(false, Ordering::SeqCst);
    SELFTEST_FAILED.store(0, Ordering::SeqCst);
    vanish_core::log::event("selftest.started", &[("mode", &runner.mode)]);
    match tiny_http::Server::http("127.0.0.1:0") {
        Ok(server) => {
            let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
            if port == 0 {
                runner.record("local test server starts", false, "no port assigned");
                runner.finish(st, post, true);
                st.selftest = Some(runner);
                return;
            }
            runner.base = format!("http://127.0.0.1:{port}");
            let data = runner.data.clone();
            let stop = runner.stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    match server.recv_timeout(Duration::from_millis(100)) {
                        Ok(Some(request)) => handle_http(request, &data),
                        Ok(None) => {}
                        Err(_) => break,
                    }
                }
            });
        }
        Err(e) => {
            runner.record(
                "local test server starts",
                false,
                format!("bind failed: {e}"),
            );
            runner.finish(st, post, true);
            st.selftest = Some(runner);
            return;
        }
    }
    match start_tls_server(runner.stop.clone()) {
        Some((port, attempts)) => {
            runner.tls_port = Some(port);
            runner.tls_attempts = Some(attempts);
        }
        None => {
            runner.record(
                "local TLS test server starts",
                false,
                "bind or TLS config failed",
            );
            runner.finish(st, post, true);
            st.selftest = Some(runner);
            return;
        }
    }
    // Install deterministic test rules for the adblock checks.
    st.filter
        .engine
        .replace_lists("/ads/banner.js\n", "/track/pixel.gif\n");
    st.filter.enabled.store(true, Ordering::Relaxed);
    st.filter.lists_loaded.store(true, Ordering::Relaxed);
    st.settings.filtering_enabled = true;
    st.update_in_progress = false;
    st.new_session(post, false);
    runner.session_a = st.sessions.last().map(|s| s.paths.id.clone());
    runner.step = 0;
    runner.step_started = Instant::now();
    let stop = runner.stop.clone();
    std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) && state::ui_alive() {
            std::thread::sleep(Duration::from_millis(120));
            if stop.load(Ordering::SeqCst) || !state::ui_alive() {
                break;
            }
            state::post_to_ui(crate::selftest::tick);
        }
    });
    st.selftest = Some(runner);
}

/// Called from CEF event handlers and from the ticker thread.
pub fn tick() {
    if !state::ui_alive() {
        return;
    }
    let mut post = Post::default();
    let ran = with_state(|st| {
        if st.selftest.as_ref().map(|r| !r.active).unwrap_or(true) {
            return false;
        }
        let Some(mut runner) = st.selftest.take() else {
            return false;
        };
        runner.poll(st, &mut post);
        let active = runner.active;
        st.selftest = Some(runner);
        active
    })
    .unwrap_or(false);
    if ran
        || post.refresh
        || !post.close_browsers.is_empty()
        || post.quit
        || post.open_panel.is_some()
    {
        state::run_post(post);
    }
}
