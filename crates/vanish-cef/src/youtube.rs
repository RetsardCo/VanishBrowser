//! In-page YouTube ad removal.
//!
//! YouTube serves video ads from the same servers as normal videos, so URL
//! filter lists cannot block them. Like Brave and uBlock Origin, Vanish
//! injects a small script into YouTube pages. The script removes ad entries
//! from the player response (inline, fetch and XHR) and skips or hides ads
//! that still reach the page.
//!
//! The script is injected at V8 context creation (before page scripts run)
//! and again when the page finishes loading, as a fallback. It guards itself
//! with `window.__vanishYT`, so running it twice has no extra effect.

use cef::*;
use vanish_core::policy::host_of;

/// True for youtube.com and its subdomains (www, m, music, ...).
pub fn is_youtube_page(url: &str) -> bool {
    host_of(url)
        .map(|h| h == "youtube.com" || h.ends_with(".youtube.com"))
        .unwrap_or(false)
}

/// Execute the YouTube ad skipper in `frame` when the page is on YouTube.
pub fn inject_if_youtube(frame: &mut Frame) {
    let url = CefString::from(&frame.url()).to_string();
    if is_youtube_page(&url) {
        let code = CefString::from(YOUTUBE_AD_SKIPPER);
        let name = CefString::from("vanish-youtube-ad-skipper.js");
        frame.execute_java_script(Some(&code), Some(&name), 0);
        vanish_core::log::event(
            "youtube.skipper_injected",
            &[("main", if frame.is_main() != 0 { "1" } else { "0" })],
        );
    }
}

/// Script injected into YouTube pages. Kept free of external requests.
pub const YOUTUBE_AD_SKIPPER: &str = r#"
(function () {
  if (window.__vanishYT) return;
  var host = location.hostname.toLowerCase();
  if (host !== 'youtube.com' && !/\.youtube\.com$/.test(host)) return;
  window.__vanishYT = true;

  var KEYS = ['adPlacements', 'playerAds', 'adSlots', 'adBreakHeartbeatParams', 'playerAdParams'];
  function prune(o) {
    if (!o || typeof o !== 'object') return o;
    for (var i = 0; i < KEYS.length; i++) {
      try { delete o[KEYS[i]]; } catch (e) {}
    }
    if (o.playerResponse && typeof o.playerResponse === 'object') prune(o.playerResponse);
    return o;
  }

  // Inline player response: var ytInitialPlayerResponse = {...}.
  try {
    var initial;
    Object.defineProperty(window, 'ytInitialPlayerResponse', {
      configurable: true,
      enumerable: true,
      get: function () { return initial; },
      set: function (v) { initial = prune(v); }
    });
  } catch (e) {}

  // SPA navigation can replace the player response later.
  function pruneInitial() {
    try {
      var v = window.ytInitialPlayerResponse;
      if (v && (v.adPlacements || v.playerAds || v.adSlots)) prune(v);
    } catch (e) {}
  }

  function isPlayerUrl(u) {
    return typeof u === 'string' && /\/youtubei\/v1\/player(\?|$|\/)/.test(u);
  }

  // fetch(): rewrite player responses before YouTube reads them.
  try {
    var origFetch = window.fetch;
    if (origFetch) {
      window.fetch = function (input, init) {
        var url = typeof input === 'string' ? input : (input && input.url) || '';
        var p = origFetch.apply(this, arguments);
        if (!isPlayerUrl(url)) return p;
        return p.then(function (res) {
          try {
            return res.clone().text().then(function (t) {
              try {
                var d = prune(JSON.parse(t));
                var h = new Headers(res.headers);
                h.delete('content-length');
                return new Response(JSON.stringify(d), {
                  status: res.status,
                  statusText: res.statusText,
                  headers: h
                });
              } catch (e) { return res; }
            }, function () { return res; });
          } catch (e) { return res; }
        });
      };
    }
  } catch (e) {}

  // XMLHttpRequest(): rewrite player responses too.
  try {
    var origOpen = XMLHttpRequest.prototype.open;
    var origSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function (method, url) {
      try { this.__vanishUrl = url; } catch (e) {}
      return origOpen.apply(this, arguments);
    };
    XMLHttpRequest.prototype.send = function () {
      try {
        if (isPlayerUrl(this.__vanishUrl)) {
          var xhr = this;
          xhr.addEventListener('readystatechange', function () {
            if (xhr.readyState !== 4) return;
            try {
              var rt = xhr.responseType;
              var text = rt === '' || rt === 'text' ? xhr.responseText : null;
              var d = text ? prune(JSON.parse(text)) : prune(xhr.response);
              var out = JSON.stringify(d);
              if (rt === '' || rt === 'text') {
                Object.defineProperty(xhr, 'responseText', {
                  configurable: true,
                  get: function () { return out; }
                });
                Object.defineProperty(xhr, 'response', {
                  configurable: true,
                  get: function () { return out; }
                });
              } else if (rt === 'json') {
                Object.defineProperty(xhr, 'response', {
                  configurable: true,
                  get: function () { return d; }
                });
              }
            } catch (e) {}
          }, true);
        }
      } catch (e) {}
      return origSend.apply(this, arguments);
    };
  } catch (e) {}

  // Visible ad slots, banners, feed ads and the "ad blocker" warning panel.
  var AD_CSS = [
    '#player-ads',
    '#masthead-ad',
    '#panels ytd-ad-slot-renderer',
    'ytd-ad-slot-renderer',
    'ytd-in-feed-ad-layout-renderer',
    'ytd-banner-promo-renderer',
    'ytd-statement-banner-renderer',
    'ytd-display-ad-renderer',
    'ytd-promoted-sparkles-web-renderer',
    'ytd-promoted-video-renderer',
    'ytd-companion-slot-renderer',
    'ytd-action-companion-ad-renderer',
    'ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-ads"]',
    '.ytp-ad-overlay-slot',
    '.ytp-ad-overlay-container',
    'tp-yt-paper-dialog:has(ytd-enforcement-message-view-model)',
    'ytd-enforcement-message-view-model'
  ].join(',');

  function cleanDom() {
    try {
      var nodes = document.querySelectorAll(AD_CSS);
      for (var i = nodes.length - 1; i >= 0; i--) {
        var n = nodes[i];
        if (n && n.parentNode) n.parentNode.removeChild(n);
      }
    } catch (e) {}
  }

  // Skip or finish any ad that still reaches the player, then restore sound
  // and speed for the real video.
  function kickAds() {
    try {
      var players = document.querySelectorAll('.html5-video-player');
      for (var j = 0; j < players.length; j++) {
        var pl = players[j];
        var v = pl.querySelector('video');
        if (!v) continue;
        if (pl.classList.contains('ad-showing')) {
          if (!pl.__vanishAd) {
            pl.__vanishAd = true;
            pl.__vanishMuted = v.muted;
            pl.__vanishRate = v.playbackRate;
          }
          v.muted = true;
          try { v.playbackRate = 16; } catch (e) {}
          var skip = pl.querySelector('.ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button, .ytp-ad-survey-answer-button, .ytp-ad-overlay-close-button');
          if (skip) { try { skip.click(); } catch (e) {} }
          if (isFinite(v.duration) && v.duration > 0 && v.currentTime < v.duration - 0.05) {
            try { v.currentTime = v.duration; } catch (e) {}
          }
        } else if (pl.__vanishAd) {
          pl.__vanishAd = false;
          try { v.playbackRate = pl.__vanishRate || 1; } catch (e) {}
          v.muted = !!pl.__vanishMuted;
        }
      }
    } catch (e) {}
  }

  function tick() {
    pruneInitial();
    cleanDom();
    kickAds();
  }
  tick();
  setInterval(tick, 300);
})();
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_hosts_are_detected() {
        assert!(is_youtube_page("https://www.youtube.com/watch?v=abc"));
        assert!(is_youtube_page("https://youtube.com/"));
        assert!(is_youtube_page("https://m.youtube.com/watch?v=abc"));
        assert!(!is_youtube_page("https://notyoutube.com/"));
        assert!(!is_youtube_page("https://example.com/youtube.com"));
        assert!(!is_youtube_page("about:blank"));
    }

    #[test]
    fn script_covers_ads_and_guards_against_double_run() {
        assert!(YOUTUBE_AD_SKIPPER.contains("__vanishYT"));
        assert!(YOUTUBE_AD_SKIPPER.contains("adPlacements"));
        assert!(YOUTUBE_AD_SKIPPER.contains("playerAds"));
        assert!(YOUTUBE_AD_SKIPPER.contains("adSlots"));
        assert!(YOUTUBE_AD_SKIPPER.contains("ytp-ad-skip-button"));
        assert!(YOUTUBE_AD_SKIPPER.contains("ytd-ad-slot-renderer"));
        assert!(YOUTUBE_AD_SKIPPER.contains("/\\/youtubei\\/v1\\/player"));
    }
}
