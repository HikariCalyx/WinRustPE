//! Release version numbers and the `version.txt` marker. Pure, so it is a test target (no crate:: imports here).

/// `v0.5.4` -> [0, 5, 4]; compared lexicographically.
pub(crate) fn ver(s: &str) -> Option<Vec<u64>> {
    s.strip_prefix('v')?.split('.').map(|p| p.parse().ok()).collect()
}

/// `version.txt` names an older release than the installer that has just put itself in place.
pub(crate) fn marker_outdated(recorded: &str, own: &str) -> bool {
    ver(recorded.trim()).zip(ver(own)).is_some_and(|(recorded, own)| own > recorded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(ver("v0.10.0") > ver("v0.9.9"));
        assert_eq!(ver("0.5.4"), None);
        assert_eq!(ver("v1.x"), None);
    }

    #[test]
    fn an_older_marker_is_outdated() {
        assert!(marker_outdated("v0.8.4\n", "v0.8.5"));
        assert!(!marker_outdated("v0.8.5", "v0.8.5"));
        assert!(!marker_outdated("v0.8.6", "v0.8.5"));
        assert!(!marker_outdated("", "v0.8.5"));
    }
}