//! Product identity and version constants.

pub const PRODUCT_NAME: &str = "Vanish Browser";
pub const TAGLINE: &str = "Nothing stays. Nothing follows.";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// CEF/Chromium branch that this build is compiled against.
pub const CEF_VERSION: &str = "CEF 158.0.7 / Chromium 158.0.8127.108";

/// Privacy statement shown in About and on first run.
pub const PRIVACY_STATEMENT: &str = "Vanish keeps each browsing session in its own temporary folder. \
When you close a session or exit Vanish, it deletes that folder and checks that it is gone. \
Vanish has no account, no telemetry and no sync. \
Vanish does not hide your IP address and cannot erase data held by websites, your network, Windows or your SSD.";
