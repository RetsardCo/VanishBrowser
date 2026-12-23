//! Cryptographically random identifiers.

use std::fmt::Write as _;

/// Return `bytes` random bytes encoded as lowercase hexadecimal.
///
/// Uses the operating system CSPRNG through `getrandom`.
pub fn random_id(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes.max(8)];
    if getrandom::fill(&mut buf).is_err() {
        // The OS CSPRNG should never fail. If it does, refuse to invent a
        // weak identifier: fall back to a time/pid mix only for the log line
        // marker is not acceptable for session IDs, so panic is avoided by
        // returning an obviously invalid marker that callers must handle.
        return "rng-failure".to_string();
    }
    let mut out = String::with_capacity(buf.len() * 2);
    for b in buf {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// True when `id` is a 32-character lowercase hex identifier produced by
/// [`random_id`] with 16 bytes. Used to validate directory names read from
/// disk before any cleanup.
pub fn is_valid_session_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// True when `id` is a valid launch identifier (16 bytes, 32 hex chars).
pub fn is_valid_launch_id(id: &str) -> bool {
    is_valid_session_id(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_ids_are_hex_and_unique() {
        let a = random_id(16);
        let b = random_id(16);
        assert_eq!(a.len(), 32);
        assert!(is_valid_session_id(&a));
        assert_ne!(a, b);
    }

    #[test]
    fn invalid_ids_are_rejected() {
        assert!(!is_valid_session_id(".."));
        assert!(!is_valid_session_id("ABCDEF0123456789ABCDEF0123456789"));
        assert!(!is_valid_session_id("0123456789abcdef"));
        assert!(is_valid_session_id("0123456789abcdef0123456789abcdef"));
    }
}
