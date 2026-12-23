//! Thread-safe wrapper around the `adblock` matching engine.
//!
//! Two engines are kept so blocked requests can be counted as either
//! "ad" (EasyList + custom rules) or "tracker" (EasyPrivacy + Peter Lowe).

use std::sync::RwLock;

use adblock::lists::ParseOptions;
use adblock::request::Request;
use adblock::{Engine, FilterSet};

/// Category of a blocked request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockCategory {
    Ad,
    Tracker,
}

/// Result of checking one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchOutcome {
    Allowed,
    Blocked(BlockCategory),
}

/// Counts returned when a rule set is loaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoadStats {
    pub ad_rule_lines: usize,
    pub tracker_rule_lines: usize,
}

struct Inner {
    ads: Option<Engine>,
    trackers: Option<Engine>,
    stats: LoadStats,
}

/// Filtering engine. Safe to share between threads. Rule sets are swapped
/// atomically; a failed reload keeps the previous rules.
pub struct FilterEngine {
    inner: RwLock<Inner>,
}

impl Default for FilterEngine {
    fn default() -> Self {
        Self::empty()
    }
}

impl FilterEngine {
    /// Engine with no rules (allows everything).
    pub fn empty() -> Self {
        Self {
            inner: RwLock::new(Inner {
                ads: None,
                trackers: None,
                stats: LoadStats::default(),
            }),
        }
    }

    /// Build from rule texts.
    pub fn from_lists(ads_rules: &str, tracker_rules: &str) -> Self {
        let engine = Self::empty();
        engine.replace_lists(ads_rules, tracker_rules);
        engine
    }

    /// Replace both rule sets. Returns counts of rule lines loaded.
    ///
    /// Parsing happens before the write lock is taken, so request checking is
    /// never blocked by a list reload.
    pub fn replace_lists(&self, ads_rules: &str, tracker_rules: &str) -> LoadStats {
        let stats = LoadStats {
            ad_rule_lines: count_rule_lines(ads_rules),
            tracker_rule_lines: count_rule_lines(tracker_rules),
        };
        let ads = build_engine(ads_rules);
        let trackers = build_engine(tracker_rules);
        if let Ok(mut inner) = self.inner.write() {
            inner.ads = ads;
            inner.trackers = trackers;
            inner.stats = stats;
        }
        stats
    }

    /// True when at least one engine has rules loaded.
    pub fn is_loaded(&self) -> bool {
        self.inner
            .read()
            .map(|i| i.ads.is_some() || i.trackers.is_some())
            .unwrap_or(false)
    }

    /// Current rule-line counts.
    pub fn load_stats(&self) -> LoadStats {
        self.inner.read().map(|i| i.stats).unwrap_or_default()
    }

    /// Evaluate a network request.
    ///
    /// * `url`: request URL.
    /// * `source_url`: top-level document URL (used for third-party and
    ///   domain context).
    /// * `request_type`: CEF-style type (`document`, `script`, `image`,
    ///   `stylesheet`, `xhr`, `sub_frame`, `font`, `media`, `websocket`,
    ///   `ping`, `other`, ...).
    /// * `method`: HTTP method (`GET`, `POST`, ...).
    ///
    /// Unparseable requests are allowed (not blocked) and never logged.
    pub fn check(
        &self,
        url: &str,
        source_url: &str,
        request_type: &str,
        method: &str,
    ) -> MatchOutcome {
        let Ok(request) = Request::new(url, source_url, request_type, method) else {
            return MatchOutcome::Allowed;
        };
        let guard = match self.inner.read() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(trackers) = guard.trackers.as_ref() {
            if trackers.check_network_request(&request).should_block() {
                return MatchOutcome::Blocked(BlockCategory::Tracker);
            }
        }
        if let Some(ads) = guard.ads.as_ref() {
            if ads.check_network_request(&request).should_block() {
                return MatchOutcome::Blocked(BlockCategory::Ad);
            }
        }
        MatchOutcome::Allowed
    }
}

fn build_engine(rules: &str) -> Option<Engine> {
    let cleaned = sanitize_rules(rules);
    if cleaned.is_empty() {
        return None;
    }
    let mut set = FilterSet::new(false);
    // The engine parses Adblock Plus syntax; malformed lines are ignored by
    // the parser and never executed.
    set.add_filter_list(cleaned, ParseOptions::default());
    Some(Engine::new_with_filter_set(set))
}

/// Drop degenerate lines that the upstream parser can misread (for example a
/// lone `@@` turns the next rule into an exception). A kept line must have
/// at least one alphanumeric character, no control characters and a bounded
/// length. Comments and list headers are dropped; the parser does not need
/// them.
fn sanitize_rules(rules: &str) -> String {
    let mut out = String::with_capacity(rules.len().min(16 * 1024 * 1024));
    for line in rules.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('!') || t.starts_with('[') || t.len() > 8192 {
            continue;
        }
        if t.chars().any(|c| c.is_control()) {
            continue;
        }
        if !t.chars().any(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        out.push_str(t);
        out.push('\n');
    }
    out
}

/// Count filter lines (ignoring blank lines and `!` comments).
fn count_rule_lines(text: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('!') && !l.starts_with('['))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AD_RULES: &str = "\
! test ad list
||ads.example.test^
||media.example.test^$media
@@||allowed.example.test^
[Adblock Plus 2.0]
";
    const TRACKER_RULES: &str = "\
! test tracker list
||tracker.example.test^$third-party
||tracker.example.test^$script,domain=news.example.test
";

    fn engine() -> FilterEngine {
        FilterEngine::from_lists(AD_RULES, TRACKER_RULES)
    }

    #[test]
    fn exact_domain_block_is_ad() {
        let e = engine();
        assert_eq!(
            e.check(
                "https://ads.example.test/banner.js",
                "https://site.test/",
                "script",
                "GET"
            ),
            MatchOutcome::Blocked(BlockCategory::Ad)
        );
    }

    #[test]
    fn allowed_and_unrelated_requests_pass() {
        let e = engine();
        assert_eq!(
            e.check(
                "https://site.test/app.js",
                "https://site.test/",
                "script",
                "GET"
            ),
            MatchOutcome::Allowed
        );
        assert_eq!(
            e.check(
                "https://cdn.example.test/app.js",
                "https://site.test/",
                "script",
                "GET"
            ),
            MatchOutcome::Allowed
        );
    }

    #[test]
    fn exception_rule_allows_request() {
        let e = engine();
        assert_eq!(
            e.check(
                "https://allowed.example.test/x.js",
                "https://site.test/",
                "script",
                "GET"
            ),
            MatchOutcome::Allowed
        );
    }

    #[test]
    fn resource_type_rule_only_blocks_matching_type() {
        let e = engine();
        assert_eq!(
            e.check(
                "https://media.example.test/v.mp4",
                "https://site.test/",
                "media",
                "GET"
            ),
            MatchOutcome::Blocked(BlockCategory::Ad)
        );
        assert_eq!(
            e.check(
                "https://media.example.test/a.png",
                "https://site.test/",
                "image",
                "GET"
            ),
            MatchOutcome::Allowed
        );
    }

    #[test]
    fn third_party_tracker_rule_uses_top_level_context() {
        let e = engine();
        // Third-party: top-level is another site.
        assert_eq!(
            e.check(
                "https://tracker.example.test/t.js",
                "https://news.example.test/",
                "script",
                "GET"
            ),
            MatchOutcome::Blocked(BlockCategory::Tracker)
        );
        // First-party: top-level is the same site, so the third-party rule
        // must not match (the domain=script rule is script+domain only).
        assert_eq!(
            e.check(
                "https://tracker.example.test/t.js",
                "https://tracker.example.test/",
                "image",
                "GET"
            ),
            MatchOutcome::Allowed
        );
    }

    #[test]
    fn domain_scoped_script_rule() {
        let e = engine();
        assert_eq!(
            e.check(
                "https://tracker.example.test/t.js",
                "https://news.example.test/article",
                "script",
                "GET"
            ),
            MatchOutcome::Blocked(BlockCategory::Tracker)
        );
        assert_eq!(
            e.check(
                "https://tracker.example.test/t.png",
                "https://other.example.test/",
                "image",
                "GET"
            ),
            MatchOutcome::Allowed
        );
    }

    #[test]
    fn malformed_rules_do_not_break_engine() {
        let weird = "||\n@@\n$$$$\n/[/\nnot a rule !!!\n|http://\n||broken.example.test^$unknownoption\n||good.example.test^\n";
        let e = FilterEngine::from_lists(weird, "");
        assert_eq!(
            e.check(
                "https://good.example.test/x",
                "https://site.test/",
                "image",
                "GET"
            ),
            MatchOutcome::Blocked(BlockCategory::Ad)
        );
        assert_eq!(
            e.check("https://site.test/x", "https://site.test/", "image", "GET"),
            MatchOutcome::Allowed
        );
    }

    #[test]
    fn empty_and_invalid_requests_are_allowed() {
        let e = engine();
        assert_eq!(
            e.check("", "https://site.test/", "script", "GET"),
            MatchOutcome::Allowed
        );
        assert_eq!(
            e.check("not a url", "https://site.test/", "script", "GET"),
            MatchOutcome::Allowed
        );
        let empty = FilterEngine::empty();
        assert_eq!(
            empty.check(
                "https://ads.example.test/x",
                "https://site.test/",
                "script",
                "GET"
            ),
            MatchOutcome::Allowed
        );
        assert!(!empty.is_loaded());
    }

    #[test]
    fn hot_swap_of_rules_is_visible_to_later_checks() {
        let e = FilterEngine::from_lists("||first.example.test^\n", "");
        assert_eq!(
            e.check(
                "https://first.example.test/",
                "https://s.test/",
                "image",
                "GET"
            ),
            MatchOutcome::Blocked(BlockCategory::Ad)
        );
        e.replace_lists("||second.example.test^\n", "");
        assert_eq!(
            e.check(
                "https://first.example.test/",
                "https://s.test/",
                "image",
                "GET"
            ),
            MatchOutcome::Allowed
        );
        assert_eq!(
            e.check(
                "https://second.example.test/",
                "https://s.test/",
                "image",
                "GET"
            ),
            MatchOutcome::Blocked(BlockCategory::Ad)
        );
    }

    #[test]
    fn engine_is_shareable_across_threads() {
        let e = std::sync::Arc::new(engine());
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let e = e.clone();
                std::thread::spawn(move || {
                    for _ in 0..200 {
                        assert!(matches!(
                            e.check(
                                "https://ads.example.test/x",
                                "https://s.test/",
                                "script",
                                "GET"
                            ),
                            MatchOutcome::Blocked(BlockCategory::Ad)
                        ));
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
    }
}
