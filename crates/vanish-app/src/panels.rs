//! Panel views (Settings, Downloads, Permissions, About) and their actions.

use std::path::PathBuf;

use cef::ImplDownloadItemCallback;

use vanish_core::log;
use vanish_core::settings::AppSettings;
use vanish_platform as platform;
use vanish_ui::{EditField, PanelItem, PanelKind, PanelView};

use crate::state::{self, DownloadState, PanelAction, Post, run_post, with_state};

pub fn panel_view(kind: PanelKind) -> PanelView {
    match kind {
        PanelKind::Settings => settings_view(),
        PanelKind::Downloads => downloads_view(),
        PanelKind::Permissions => permissions_view(),
        PanelKind::About => about_view(),
    }
}

fn settings_view() -> PanelView {
    let mut map: Vec<PanelAction> = Vec::new();
    let mut view = PanelView::default();
    let built = with_state(|st| {
        let s = st.settings.clone();
        let stats = st.filter.engine.load_stats();
        view.items.push(PanelItem {
            label: "Ad and tracker blocking".to_string(),
            detail: "Master switch for network filtering in every session".to_string(),
            clickable: true,
            toggle: Some(s.filtering_enabled),
        });
        map.push(PanelAction::ToggleFiltering);
        view.items.push(PanelItem {
            label: "EasyList".to_string(),
            detail: "Advertisement rules · easylist.to".to_string(),
            clickable: true,
            toggle: Some(s.easylist),
        });
        map.push(PanelAction::ToggleList(true));
        view.items.push(PanelItem {
            label: "EasyPrivacy".to_string(),
            detail: "Tracking rules · easylist.to".to_string(),
            clickable: true,
            toggle: Some(s.easyprivacy),
        });
        map.push(PanelAction::TogglePrivacy);
        view.items.push(PanelItem {
            label: "Peter Lowe's list".to_string(),
            detail: "Ad and tracking servers · pgl.yoyo.org".to_string(),
            clickable: true,
            toggle: Some(s.peter_lowe),
        });
        map.push(PanelAction::TogglePeterLowe);
        view.items.push(PanelItem {
            label: "Update filter lists now".to_string(),
            detail: if st.update_in_progress {
                "Updating over HTTPS from the fixed source list…".to_string()
            } else {
                "Downloads fresh copies over HTTPS; cached lists stay if an update fails"
                    .to_string()
            },
            clickable: !st.update_in_progress,
            toggle: None,
        });
        map.push(PanelAction::UpdateLists);
        view.items.push(PanelItem {
            label: "Apply custom rules".to_string(),
            detail: "Reload the engine with the custom rules in the box below".to_string(),
            clickable: true,
            toggle: None,
        });
        map.push(PanelAction::ApplyCustomRules);
        view.edit = Some(EditField {
            label: "Custom rules (Adblock Plus syntax, one per line)".to_string(),
            text: s.custom_rules.clone(),
        });
        view.lines
            .push(if stats.ad_rule_lines + stats.tracker_rule_lines > 0 {
                format!(
                    "Loaded rules: {} ad rule lines, {} tracker rule lines.",
                    stats.ad_rule_lines, stats.tracker_rule_lines
                )
            } else {
                "No filter rules are loaded yet. Choose Update filter lists now.".to_string()
            });
        view.footer =
            "Settings contain preferences only. Vanish does not store browsing data here."
                .to_string();
        st.settings.clone()
    });
    let _ = built;
    with_state(|st| {
        st.panel_map = map;
    });
    view
}

fn format_size(bytes: i64) -> String {
    if bytes <= 0 {
        return "unknown size".to_string();
    }
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else if b >= 1024.0 {
        format!("{:.1} KB", b / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

fn downloads_view() -> PanelView {
    let mut map: Vec<PanelAction> = Vec::new();
    let mut view = PanelView::default();
    with_state(|st| {
        let Some(si) = st.active else {
            return;
        };
        let Some(s) = st.sessions.get(si) else {
            return;
        };
        view.lines.push(format!(
            "Downloads for {} are stored in a temporary folder inside the session.",
            s.label
        ));
        view.lines.push(
            "Vanish deletes that folder when the session is destroyed. Use Save as… to copy a finished download to a folder you choose."
                .to_string(),
        );
        for (di, d) in s.downloads.iter().enumerate().rev() {
            match d.state {
                DownloadState::InProgress => {
                    let detail = if d.total > 0 {
                        format!(
                            "{} · {}% of {} · temporary",
                            d.origin,
                            d.percent,
                            format_size(d.total)
                        )
                    } else {
                        format!("{} · receiving… · temporary", d.origin)
                    };
                    view.items.push(PanelItem {
                        label: format!("Cancel download — {}", d.name),
                        detail,
                        clickable: d.cancel.is_some(),
                        toggle: None,
                    });
                    map.push(PanelAction::CancelDownload(si, di));
                }
                DownloadState::Complete => {
                    view.items.push(PanelItem {
                        label: format!("Save as… — {}", d.name),
                        detail: format!(
                            "{} · {} · finished in temporary storage",
                            d.origin,
                            format_size(d.total.max(d.received))
                        ),
                        clickable: true,
                        toggle: None,
                    });
                    map.push(PanelAction::SaveDownload(si, di));
                }
                DownloadState::Saved => {
                    view.items.push(PanelItem {
                        label: d.name.clone(),
                        detail: format!("{} · saved to your chosen folder", d.origin),
                        clickable: false,
                        toggle: None,
                    });
                    map.push(PanelAction::SaveDownload(si, di));
                }
                DownloadState::Canceled => {
                    view.items.push(PanelItem {
                        label: d.name.clone(),
                        detail: format!("{} · cancelled", d.origin),
                        clickable: false,
                        toggle: None,
                    });
                    map.push(PanelAction::CancelDownload(si, di));
                }
                DownloadState::Interrupted => {
                    view.items.push(PanelItem {
                        label: d.name.clone(),
                        detail: format!("{} · interrupted", d.origin),
                        clickable: false,
                        toggle: None,
                    });
                    map.push(PanelAction::CancelDownload(si, di));
                }
            }
        }
        if s.downloads.is_empty() {
            view.lines.push("No downloads in this session.".to_string());
        }
        view.footer =
            "Unsaved downloads are removed with the session. Saved copies stay where you put them."
                .to_string();
    });
    with_state(|st| {
        st.panel_map = map;
    });
    view
}

fn permissions_view() -> PanelView {
    let mut map: Vec<PanelAction> = Vec::new();
    let mut view = PanelView::default();
    with_state(|st| {
        let Some(si) = st.active else {
            return;
        };
        let Some(s) = st.sessions.get(si) else {
            return;
        };
        view.lines.push(format!(
            "Permissions granted in {}. Each grant lasts for this session only.",
            s.label
        ));
        view.lines.push(
            "Vanish asks before a site uses a permission. Destroying the session removes every grant."
                .to_string(),
        );
        for (i, g) in s.permissions.iter().enumerate() {
            view.items.push(PanelItem {
                label: format!("Revoke {}", g.permission),
                detail: format!("{} · applies until this session is destroyed", g.origin),
                clickable: true,
                toggle: None,
            });
            map.push(PanelAction::RevokePermission(i));
        }
        if !s.permissions.is_empty() {
            view.items.push(PanelItem {
                label: "Reset all permissions for this session".to_string(),
                detail: "Revoke every grant listed above".to_string(),
                clickable: true,
                toggle: None,
            });
            map.push(PanelAction::ResetPermissions);
        } else {
            view.lines
                .push("No permissions have been granted in this session.".to_string());
        }
        view.footer =
            "Camera, microphone, location, notifications and clipboard requests all ask first."
                .to_string();
    });
    with_state(|st| {
        st.panel_map = map;
    });
    view
}

fn about_view() -> PanelView {
    let mut view = PanelView::default();
    view.lines.push(format!(
        "{} {}",
        vanish_core::version::PRODUCT_NAME,
        vanish_core::version::APP_VERSION
    ));
    view.lines.push(vanish_core::version::TAGLINE.to_string());
    view.lines
        .push(format!("Engine: {}", vanish_core::version::CEF_VERSION));
    view.lines
        .push(vanish_core::version::PRIVACY_STATEMENT.to_string());
    view.lines.push(
        "Each session has its own cookies, cache, local storage, IndexedDB, service workers, permissions and temporary downloads."
            .to_string(),
    );
    view.lines
        .push("No telemetry. No account. No sync. No remote debugging port.".to_string());
    view.lines.push(
        "Third-party software: Chromium and CEF (BSD-style licence), adblock-rust (MPL-2.0), Rust crates listed in THIRD_PARTY_NOTICES.md."
            .to_string(),
    );
    view.lines.push(
        "Filter lists: EasyList and EasyPrivacy (easylist.to, CC BY-SA 3.0 / GPLv3) and Peter Lowe's Ad and tracking server list (pgl.yoyo.org)."
            .to_string(),
    );
    view.lines.push(
        "Vanish deletes its own temporary folders and verifies removal. It cannot erase copies held by websites, your network, Windows or your SSD."
            .to_string(),
    );
    view.footer = "© Vanish Browser. Nothing stays. Nothing follows.".to_string();
    with_state(|st| {
        st.panel_map.clear();
    });
    view
}

// ---------------------------------------------------------------------------
// Panel actions
// ---------------------------------------------------------------------------

pub fn on_panel_item(index: usize, edit_text: Option<String>) {
    let Some(action) = with_state(|st| st.panel_map.get(index).cloned()).flatten() else {
        return;
    };
    match action {
        PanelAction::ToggleFiltering => {
            let mut post = Post::default();
            with_state(|st| {
                st.settings.filtering_enabled = !st.settings.filtering_enabled;
                st.save_settings_pub();
                let stats = st.rebuild_engine_pub();
                st.status_text = if st.settings.filtering_enabled {
                    if stats.ad_rule_lines + stats.tracker_rule_lines > 0 {
                        "Protection is on.".to_string()
                    } else {
                        "Protection is on. No filter lists are loaded yet.".to_string()
                    }
                } else {
                    "Protection is off. Vanish is not blocking network requests.".to_string()
                };
                log::event(
                    "filter.toggled",
                    &[(
                        "enabled",
                        if st.settings.filtering_enabled {
                            "1"
                        } else {
                            "0"
                        },
                    )],
                );
                post.refresh = true;
            });
            run_post(post);
        }
        PanelAction::ToggleList(is_ads) => {
            let _ = is_ads;
            toggle_setting(|s| s.easylist = !s.easylist, "EasyList");
        }
        PanelAction::TogglePrivacy => {
            toggle_setting(|s| s.easyprivacy = !s.easyprivacy, "EasyPrivacy");
        }
        PanelAction::TogglePeterLowe => {
            toggle_setting(|s| s.peter_lowe = !s.peter_lowe, "Peter Lowe's list");
        }
        PanelAction::UpdateLists => state::start_list_update_manual(),
        PanelAction::ApplyCustomRules => {
            let text = edit_text.unwrap_or_default();
            let mut post = Post::default();
            with_state(|st| {
                st.settings.custom_rules = text.chars().take(200_000).collect();
                st.save_settings_pub();
                let count = st.settings.custom_rule_lines().len();
                st.rebuild_engine_pub();
                let enabled = st.settings.filtering_enabled;
                st.status_text = if enabled {
                    format!("Custom rules applied: {count} rule line(s).")
                } else {
                    format!("Custom rules saved ({count} rule line(s)). Protection is off.")
                };
                log::event(
                    "filter.custom_rules_applied",
                    &[("lines", &count.to_string())],
                );
                post.refresh = true;
            });
            run_post(post);
        }
        PanelAction::SaveDownload(si, di) => save_download(si, di),
        PanelAction::CancelDownload(si, di) => cancel_download(si, di),
        PanelAction::RevokePermission(i) => {
            let mut post = Post::default();
            with_state(|st| {
                if let Some(s) = st.active.and_then(|si| st.sessions.get_mut(si)) {
                    if i < s.permissions.len() {
                        s.permissions.remove(i);
                        st.status_text = "Permission revoked for this session.".to_string();
                        post.refresh = true;
                    }
                }
            });
            run_post(post);
        }
        PanelAction::ResetPermissions => {
            let mut post = Post::default();
            with_state(|st| {
                if let Some(s) = st.active.and_then(|si| st.sessions.get_mut(si)) {
                    let n = s.permissions.len();
                    s.permissions.clear();
                    if n > 0 {
                        st.status_text = "All permissions for this session were reset.".to_string();
                        post.refresh = true;
                    }
                }
            });
            run_post(post);
        }
    }
}

fn toggle_setting(change: impl FnOnce(&mut AppSettings), name: &str) {
    let mut post = Post::default();
    with_state(|st| {
        change(&mut st.settings);
        st.save_settings_pub();
        let stats = st.rebuild_engine_pub();
        st.status_text = format!(
            "{name} updated. Loaded rules: {} ad, {} tracker.",
            stats.ad_rule_lines, stats.tracker_rule_lines
        );
        log::event("filter.list_toggled", &[("list", name)]);
        post.refresh = true;
    });
    run_post(post);
}

fn save_download(si: usize, di: usize) {
    // Collect what is needed, then show the dialog without the state lock.
    let info: Option<(String, PathBuf, PathBuf, bool)> = with_state(|st| {
        let s = st.sessions.get(si)?;
        let d = s.downloads.get(di)?;
        if d.state != DownloadState::Complete {
            return None;
        }
        let staged = d.staged.clone()?;
        Some((d.name.clone(), staged, s.paths.staging_dir.clone(), true))
    })
    .flatten();
    let Some((name, staged, staging, _)) = info else {
        return;
    };
    // Validate the staged file is inside this session's staging directory.
    if !vanish_core::paths::path_is_within(&staging, &staged)
        || platform::has_reparse_component(&staging, &staged)
        || !staged.is_file()
    {
        let mut post = Post::default();
        with_state(|st| {
            st.status_text =
                "Could not save the file: the temporary copy is no longer valid.".to_string();
            post.refresh = true;
        });
        run_post(post);
        return;
    }
    let Some(dest) = platform::save_file_dialog("Save download", &name, "All files (*.*)") else {
        return;
    };
    let mut post = Post::default();
    let copied = std::fs::copy(&staged, &dest);
    match copied {
        Ok(bytes) => {
            log::event("download.saved", &[("bytes", &bytes.to_string())]);
            with_state(|st| {
                if let Some(d) = st
                    .sessions
                    .get_mut(si)
                    .and_then(|s| s.downloads.get_mut(di))
                {
                    d.state = DownloadState::Saved;
                    d.dest = Some(dest);
                }
                st.status_text = format!("Saved {name} to the folder you chose.");
                post.refresh = true;
            });
        }
        Err(_) => {
            log::event("download.save_failed", &[]);
            with_state(|st| {
                st.status_text = "Could not save the file to that folder.".to_string();
                post.refresh = true;
            });
        }
    }
    run_post(post);
}

fn cancel_download(si: usize, di: usize) {
    let cb = with_state(|st| {
        let d = st
            .sessions
            .get_mut(si)
            .and_then(|s| s.downloads.get_mut(di))?;
        if d.state != DownloadState::InProgress {
            return None;
        }
        d.cancel.take()
    })
    .flatten();
    let mut post = Post::default();
    if let Some(cb) = cb {
        cb.cancel();
        with_state(|st| {
            if let Some(d) = st
                .sessions
                .get_mut(si)
                .and_then(|s| s.downloads.get_mut(di))
            {
                if d.state == DownloadState::InProgress {
                    d.state = DownloadState::Canceled;
                }
            }
            st.status_text = "Download cancelled.".to_string();
            post.refresh = true;
        });
        run_post(post);
    }
}
