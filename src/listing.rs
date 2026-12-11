//! The set of tool names a client would be listed.
//!
//! Change detection compares this set, never the transport's current state:
//! today it is fed from the discovery catalog, and in phase 2 the state
//! machine (`enabled` + quarantine + `expose_tools`) becomes the source and
//! the catalog follows it.

use std::collections::BTreeSet;

/// Ordered set of listed tool names.
#[derive(Debug, Default, Clone)]
pub struct ListingSet {
    names: BTreeSet<String>,
}

impl ListingSet {
    /// An empty listing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the set and report whether the listing actually changed.
    ///
    /// The set is built first: comparing lengths would treat `["a", "a"]` as
    /// different from `["a"]` (spec v0.6 P0-6).
    pub fn replace_with(&mut self, names: &[String]) -> bool {
        let next: BTreeSet<String> = names.iter().cloned().collect();
        if next == self.names {
            return false;
        }
        self.names = next;
        true
    }

    /// Seed the set at startup without reporting a change.
    ///
    /// Startup only. Calling it while serving discards the comparison baseline
    /// and loses the next real change (spec v0.6 P0-7).
    pub fn prime(&mut self, names: &[String]) {
        debug_assert!(
            self.names.is_empty(),
            "prime is startup-only; use replace_with while serving"
        );
        self.names = names.iter().cloned().collect();
    }

    /// Number of listed tools.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether nothing is listed.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_reports_only_real_changes() {
        let mut set = ListingSet::new();
        assert!(set.replace_with(&["b".into(), "a".into()]));
        assert!(!set.replace_with(&["a".into(), "b".into()]));
        assert!(set.replace_with(&["a".into()]));
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn duplicates_do_not_count_as_a_change() {
        let mut set = ListingSet::new();
        assert!(set.replace_with(&["a".into(), "a".into()]));
        assert!(!set.replace_with(&["a".into()]));
    }

    #[test]
    fn prime_does_not_count_as_a_change() {
        let mut set = ListingSet::new();
        assert!(set.is_empty());
        set.prime(&["a".into()]);
        assert!(!set.is_empty());
        assert!(!set.replace_with(&["a".into()]));
    }
}
