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
    pub fn replace_with(&mut self, names: &[String]) -> bool {
        let changed = self.names.len() != names.len() || names.iter().any(|n| !self.names.contains(n));
        if changed {
            self.names = names.iter().cloned().collect();
        }
        changed
    }

    /// Seed the set without reporting a change (startup).
    pub fn prime(&mut self, names: &[String]) {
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
    fn prime_does_not_count_as_a_change() {
        let mut set = ListingSet::new();
        set.prime(&["a".into()]);
        assert!(!set.replace_with(&["a".into()]));
    }
}
