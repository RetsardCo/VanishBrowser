//! Pure layout computation for the chrome, plus hit testing.
//!
//! Kept free of Win32 calls so it can be unit tested.

use crate::{Rect, UiAction, UiModel};

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: UiAction,
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub scale: f32,
    pub top_bar: Rect,
    pub tab_bar: Rect,
    pub nav_bar: Rect,
    pub content: Rect,
    pub status_bar: Rect,
    pub address_edit: Rect,
    pub hits: Vec<HitRegion>,
    pub empty_button: Option<Rect>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            scale: 1.0,
            top_bar: Rect::default(),
            tab_bar: Rect::default(),
            nav_bar: Rect::default(),
            content: Rect::default(),
            status_bar: Rect::default(),
            address_edit: Rect::default(),
            hits: Vec::new(),
            empty_button: None,
        }
    }
}

impl Layout {
    /// Return the first action whose region contains the point.
    pub fn hit(&self, x: i32, y: i32) -> Option<&UiAction> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(x, y))
            .map(|h| &h.action)
    }

    fn push(&mut self, x: i32, y: i32, w: i32, h: i32, action: UiAction) {
        if w > 0 && h > 0 {
            self.hits.push(HitRegion {
                rect: Rect::new(x, y, w, h),
                action,
            });
        }
    }
}

fn scaled(v: f32, s: f32) -> i32 {
    (v * s).round() as i32
}

pub fn compute(width: i32, height: i32, scale: f32, model: &UiModel) -> Layout {
    let s = scale.clamp(1.0, 4.0);
    let w = width.max(1);
    let h = height.max(1);
    let mut l = Layout {
        scale: s,
        ..Default::default()
    };

    let top_h = scaled(44.0, s);
    let tab_h = scaled(36.0, s);
    let nav_h = scaled(44.0, s);
    let status_h = scaled(34.0, s);

    l.top_bar = Rect::new(0, 0, w, top_h);
    l.tab_bar = Rect::new(0, top_h, w, tab_h);
    l.nav_bar = Rect::new(0, top_h + tab_h, w, nav_h);
    let content_y = top_h + tab_h + nav_h;
    let content_h = (h - content_y - status_h).max(0);
    l.content = Rect::new(0, content_y, w, content_h);
    l.status_bar = Rect::new(0, h - status_h, w, status_h);

    // ---- Top bar ----------------------------------------------------------
    // Right side buttons, right-to-left: Destroy All, Downloads, Settings.
    let mut right = w - scaled(8.0, s);
    let destroy_w = scaled(90.0, s);
    if model.sessions.len() >= 1 {
        right -= destroy_w;
        l.push(
            right,
            scaled(8.0, s),
            destroy_w,
            scaled(28.0, s),
            UiAction::DestroyAll,
        );
        right -= scaled(6.0, s);
    }
    let downloads_label_w = scaled(96.0, s);
    right -= downloads_label_w;
    l.push(
        right,
        scaled(8.0, s),
        downloads_label_w,
        scaled(28.0, s),
        UiAction::OpenDownloads,
    );
    right -= scaled(4.0, s);
    let settings_w = scaled(64.0, s);
    right -= settings_w;
    l.push(
        right,
        scaled(8.0, s),
        settings_w,
        scaled(28.0, s),
        UiAction::OpenSettings,
    );

    // Left side: logo + wordmark take ~112 logical px.
    let sessions_x = scaled(116.0, s);
    let new_session_w = scaled(124.0, s);
    let sessions_avail = (right - scaled(8.0, s) - sessions_x - new_session_w).max(0);
    let count = model.sessions.len() as i32;
    let gap = scaled(6.0, s);
    let pill_w = if count > 0 {
        ((sessions_avail - gap * (count - 1)) / count).clamp(scaled(76.0, s), scaled(150.0, s))
    } else {
        scaled(120.0, s)
    };
    let mut x = sessions_x;
    for (i, _session) in model.sessions.iter().enumerate() {
        if x + pill_w > right {
            break;
        }
        l.push(
            x,
            scaled(8.0, s),
            pill_w,
            scaled(28.0, s),
            UiAction::SelectSession(i),
        );
        x += pill_w + gap;
    }
    if x + new_session_w <= right + gap {
        l.push(
            x,
            scaled(8.0, s),
            new_session_w,
            scaled(28.0, s),
            UiAction::NewSession,
        );
    }

    // ---- Tab bar ----------------------------------------------------------
    let pad = scaled(8.0, s);
    let tabs = model.tabs.len() as i32;
    let new_tab_w = scaled(32.0, s);
    let tabs_avail = (w - pad * 2 - new_tab_w - gap).max(0);
    let tab_w = if tabs > 0 {
        ((tabs_avail - gap * (tabs - 1)) / tabs).clamp(scaled(88.0, s), scaled(220.0, s))
    } else {
        0
    };
    let mut tx = pad;
    let tab_y = top_h + scaled(4.0, s);
    let tab_item_h = tab_h - scaled(4.0, s);
    for (i, _tab) in model.tabs.iter().enumerate() {
        if tx + tab_w > w - pad - new_tab_w {
            break;
        }
        l.push(tx, tab_y, tab_w, tab_item_h, UiAction::SelectTab(i));
        let close_w = scaled(22.0, s);
        l.push(
            tx + tab_w - close_w - scaled(4.0, s),
            tab_y + scaled(2.0, s),
            close_w,
            tab_item_h - scaled(4.0, s),
            UiAction::CloseTab(i),
        );
        tx += tab_w + gap;
    }
    l.push(tx, tab_y, new_tab_w, tab_item_h, UiAction::NewTab);

    // ---- Navigation bar ---------------------------------------------------
    let nav_y = top_h + tab_h;
    let btn = scaled(34.0, s);
    let btn_y = nav_y + (nav_h - btn) / 2;
    let mut nx = scaled(8.0, s);
    if model.can_back {
        l.push(nx, btn_y, btn, btn, UiAction::Back);
    }
    nx += btn + scaled(4.0, s);
    if model.can_forward {
        l.push(nx, btn_y, btn, btn, UiAction::Forward);
    }
    nx += btn + scaled(4.0, s);
    let reload_action = if model.is_loading {
        UiAction::Stop
    } else {
        UiAction::Reload
    };
    l.push(nx, btn_y, btn, btn, reload_action);
    nx += btn + scaled(8.0, s);
    // Search engine picker pill before the address field.
    let engine_w = scaled(128.0, s);
    l.push(nx, btn_y, engine_w, btn, UiAction::SearchEngine);
    nx += engine_w + scaled(6.0, s);
    let edit_x = nx;
    let edit_w = (w - edit_x - scaled(10.0, s)).max(40);
    let edit_h = scaled(30.0, s);
    l.address_edit = Rect::new(edit_x, nav_y + (nav_h - edit_h) / 2, edit_w, edit_h);

    // ---- Status bar -------------------------------------------------------
    let sy = h - status_h;
    let sb_h = status_h;
    let mut sb_right = w - scaled(8.0, s);
    let btn_h = scaled(24.0, s);
    let btn_y2 = sy + (sb_h - btn_h) / 2;
    if model.has_active_session && !model.cleanup_in_progress {
        let cw = scaled(116.0, s);
        sb_right -= cw;
        l.push(sb_right, btn_y2, cw, btn_h, UiAction::CloseAndDestroy);
        sb_right -= scaled(6.0, s);
    }
    if model.retry_available {
        let rw = scaled(96.0, s);
        sb_right -= rw;
        l.push(sb_right, btn_y2, rw, btn_h, UiAction::RetryCleanup);
        sb_right -= scaled(6.0, s);
    }
    if model.allowlist_available {
        let aw = scaled(118.0, s);
        sb_right -= aw;
        l.push(sb_right, btn_y2, aw, btn_h, UiAction::ToggleAllowlist);
    }

    // ---- Empty content state ---------------------------------------------
    if model.empty_state && l.content.h > scaled(200.0, s) {
        let bw = scaled(160.0, s);
        let bh = scaled(40.0, s);
        let bx = l.content.x + (l.content.w - bw) / 2;
        let by = l.content.y + l.content.h / 2 + scaled(40.0, s);
        l.empty_button = Some(Rect::new(bx, by, bw, bh));
    }

    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SessionItem, TabItem};

    fn model_two_sessions() -> UiModel {
        UiModel {
            sessions: vec![
                SessionItem {
                    label: "Session 01".into(),
                    state: "Active".into(),
                    active: true,
                    failed: false,
                },
                SessionItem {
                    label: "Session 02".into(),
                    state: "Active".into(),
                    active: false,
                    failed: false,
                },
            ],
            tabs: vec![
                TabItem {
                    title: "Example".into(),
                    active: true,
                    loading: false,
                },
                TabItem {
                    title: "Docs".into(),
                    active: false,
                    loading: true,
                },
            ],
            active_session_label: "Session 01".into(),
            active_session_state: "Active".into(),
            has_active_session: true,
            can_back: true,
            can_forward: true,
            protection_on: true,
            lists_loaded: true,
            allowlist_available: true,
            ..Default::default()
        }
    }

    #[test]
    fn regions_are_ordered_and_inside_client() {
        let m = model_two_sessions();
        let l = compute(1280, 800, 1.0, &m);
        assert_eq!(l.top_bar.h, 44);
        assert_eq!(l.tab_bar.y, 44);
        assert_eq!(l.nav_bar.y, 80);
        assert_eq!(l.content.y, 124);
        assert_eq!(l.status_bar.bottom(), 800);
        assert_eq!(l.content.bottom(), l.status_bar.y);
        assert!(l.address_edit.w > 200);
        for hit in &l.hits {
            assert!(hit.rect.x >= 0, "{hit:?}");
            assert!(hit.rect.right() <= 1280, "{hit:?}");
            assert!(hit.rect.y >= 0, "{hit:?}");
            assert!(hit.rect.bottom() <= 800, "{hit:?}");
        }
    }

    #[test]
    fn hit_testing_finds_controls() {
        let m = model_two_sessions();
        let l = compute(1280, 800, 1.0, &m);
        let new_session = l
            .hits
            .iter()
            .find(|h| h.action == UiAction::NewSession)
            .expect("new session button");
        assert_eq!(
            l.hit(new_session.rect.x + 2, new_session.rect.y + 2),
            Some(&UiAction::NewSession)
        );
        let back = l.hits.iter().find(|h| h.action == UiAction::Back).unwrap();
        assert_eq!(
            l.hit(back.rect.x + 5, back.rect.y + 5),
            Some(&UiAction::Back)
        );
        // Search engine picker sits between reload and the address bar.
        let engine_hit = l
            .hits
            .iter()
            .find(|h| h.action == UiAction::SearchEngine)
            .expect("search engine button");
        assert!(engine_hit.rect.right() <= l.address_edit.x);
        assert_eq!(
            l.hit(engine_hit.rect.x + 4, engine_hit.rect.y + 4),
            Some(&UiAction::SearchEngine)
        );
        // Reload button becomes Stop while loading.
        let mut loading = m.clone();
        loading.is_loading = true;
        let l2 = compute(1280, 800, 1.0, &loading);
        assert!(l2.hits.iter().any(|h| h.action == UiAction::Stop));
        assert!(!l2.hits.iter().any(|h| h.action == UiAction::Reload));
    }

    #[test]
    fn close_tab_button_overrides_tab_select() {
        let m = model_two_sessions();
        let l = compute(1280, 800, 1.0, &m);
        let close = l
            .hits
            .iter()
            .find(|h| h.action == UiAction::CloseTab(0))
            .expect("close button");
        assert_eq!(
            l.hit(close.rect.x + 2, close.rect.y + 2),
            Some(&UiAction::CloseTab(0)),
            "close button must win over tab selection"
        );
        let select = l
            .hits
            .iter()
            .find(|h| h.action == UiAction::SelectTab(0))
            .unwrap();
        assert_eq!(
            l.hit(select.rect.x + 5, select.rect.y + 5),
            Some(&UiAction::SelectTab(0))
        );
    }

    #[test]
    fn dpi_scaling_grows_chrome() {
        let m = model_two_sessions();
        let l2 = compute(1920, 1200, 1.5, &m);
        assert_eq!(l2.top_bar.h, 66);
        assert_eq!(l2.tab_bar.h, 54);
        assert_eq!(l2.nav_bar.h, 66);
        assert_eq!(l2.status_bar.h, 51);
    }

    #[test]
    fn many_sessions_and_tabs_do_not_overflow() {
        let mut m = model_two_sessions();
        m.sessions = (0..12)
            .map(|i| SessionItem {
                label: format!("Session {i:02}"),
                state: "Active".into(),
                active: i == 0,
                failed: false,
            })
            .collect();
        m.tabs = (0..40)
            .map(|i| TabItem {
                title: format!("Tab {i}"),
                active: i == 0,
                loading: false,
            })
            .collect();
        let l = compute(900, 600, 1.0, &m);
        for hit in &l.hits {
            assert!(hit.rect.right() <= 900, "overflowing hit region {hit:?}");
            assert!(hit.rect.bottom() <= 600, "overflowing hit region {hit:?}");
        }
        // New session button must still fit with few sessions.
        let l = compute(900, 600, 1.0, &model_two_sessions());
        assert!(l.hits.iter().any(|h| h.action == UiAction::NewSession));
    }

    #[test]
    fn empty_state_has_centered_new_session_button() {
        let m = UiModel {
            empty_state: true,
            ..Default::default()
        };
        let l = compute(1000, 700, 1.0, &m);
        let b = l.empty_button.expect("empty button");
        assert!(b.x > l.content.x && b.right() < l.content.right());
        assert!(b.y > l.content.y);
        assert_eq!(b.x + b.w / 2, l.content.x + l.content.w / 2);
    }

    #[test]
    fn status_bar_controls_follow_model() {
        let mut m = model_two_sessions();
        m.cleanup_in_progress = true;
        m.retry_available = true;
        let l = compute(1100, 700, 1.0, &m);
        assert!(!l.hits.iter().any(|h| h.action == UiAction::CloseAndDestroy));
        assert!(l.hits.iter().any(|h| h.action == UiAction::RetryCleanup));
        assert!(l.hits.iter().any(|h| h.action == UiAction::ToggleAllowlist));
    }

    #[test]
    fn tiny_window_does_not_panic() {
        let m = model_two_sessions();
        for (w, h) in [(1, 1), (200, 100), (320, 240), (640, 480)] {
            let l = compute(w, h, 1.0, &m);
            assert!(l.content.h >= 0);
            assert!(l.address_edit.w >= 40);
        }
    }
}
