//! Public tool names.
//!
//! A backend tool is published as `{backend}{separator}{tool}`, with the tool
//! part reduced so that the namespace stays unambiguous: `__` in a tool name
//! collapses to `_` (spec v0.4 §4.3). The reduction is not reversible, so
//! resolution never parses a public name — it looks the name up in a table
//! built while publishing.
//!
//! Order matters: aliases rename a tool first, then reduction runs, then the
//! public name is recorded. Filters (`expose_tools`, `hide_tools`, ...) are
//! matched against the *upstream* name before any of this.

use std::collections::HashMap;

/// Meta tools are flat: they carry no namespace and never contain the
/// separator. `execute` is reserved for the Code Mode surface and is only
/// listed when that surface is enabled.
pub const META: [&str; 6] = [
    "search",
    "describe",
    "call",
    "similar",
    "categories",
    "execute",
];

/// Whether `name` is a meta tool (management or discovery).
pub fn is_meta(name: &str) -> bool {
    META.contains(&name)
}

/// Collapse runs of two or more underscores in a tool name to one.
///
/// Only the tool part is reduced; the separator between backend and tool is
/// added afterwards and is never touched.
pub fn reduce_tool(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut underscores = 0usize;
    for ch in name.chars() {
        if ch == '_' {
            underscores += 1;
            continue;
        }
        if underscores > 0 {
            out.push('_');
            underscores = 0;
        }
        out.push(ch);
    }
    if underscores > 0 {
        out.push('_');
    }
    out
}

/// A published name and the pair it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    /// Backend that owns the tool.
    pub backend: String,
    /// Tool name as the backend knows it (before reduction).
    pub tool: String,
}

/// Bidirectional view of everything currently published.
///
/// The forward map is the only way back from a public name to a backend tool:
/// reduction loses information, so parsing is not an option.
#[derive(Debug, Default, Clone)]
pub struct PublicNames {
    forward: HashMap<String, Published>,
}

impl PublicNames {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Publish `tool` of `backend` under `alias` when given.
    ///
    /// Returns the public name, or the two conflicting names when the
    /// reduction collided with an existing entry.
    pub fn publish(
        &mut self,
        backend: &str,
        tool: &str,
        alias: Option<&str>,
        separator: &str,
    ) -> Result<String, NameConflict> {
        let local = alias.unwrap_or(tool);
        let public = format!("{backend}{separator}{}", reduce_tool(local));
        if let Some(existing) = self.forward.get(&public) {
            return Err(NameConflict {
                public: public.clone(),
                first: existing.clone(),
                second: Published {
                    backend: backend.to_string(),
                    tool: tool.to_string(),
                },
            });
        }
        self.forward.insert(
            public.clone(),
            Published {
                backend: backend.to_string(),
                tool: tool.to_string(),
            },
        );
        Ok(public)
    }

    /// Resolve a public name to the pair that publishes it.
    pub fn resolve(&self, public: &str) -> Option<&Published> {
        self.forward.get(public)
    }

    /// Number of published names.
    pub fn len(&self) -> usize {
        self.forward.len()
    }

    /// Whether nothing is published.
    pub fn is_empty(&self) -> bool {
        self.forward.is_empty()
    }

    /// Rebuild the whole table from a revision's tools.
    ///
    /// Entries are `(backend, original tool, alias)`. Called whenever the
    /// catalog changes, so a removed tool stops resolving instead of keeping
    /// a stale public name alive (spec v0.9 §11.5 / v0.8 P0-3).
    pub fn rebuild(
        &mut self,
        entries: &[(String, String, Option<String>)],
        separator: &str,
    ) -> Result<(), NameConflict> {
        self.forward.clear();
        for (backend, tool, alias) in entries {
            self.publish(backend, tool, alias.as_deref(), separator)?;
        }
        Ok(())
    }

    /// Internal name (`backend` + separator + original tool) for a public name.
    pub fn internal_for(&self, public: &str, separator: &str) -> Option<String> {
        self.resolve(public)
            .map(|p| format!("{}{}{}", p.backend, separator, p.tool))
    }

    /// Every published name, sorted. Used by the startup collision report.
    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.forward.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }
}

/// Two tools would publish under the same name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameConflict {
    /// The public name both tools would produce.
    pub public: String,
    /// The tool that claimed the name first.
    pub first: Published,
    /// The tool that collided.
    pub second: Published,
}

impl std::fmt::Display for NameConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "public tool name '{}' is produced by both '{}:{}' and '{}:{}'; \
             rename one of them (the '__' reduction is not reversible)",
            self.public,
            self.first.backend,
            self.first.tool,
            self.second.backend,
            self.second.tool
        )
    }
}

impl std::error::Error for NameConflict {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduction_collapses_only_runs_of_underscores() {
        assert_eq!(reduce_tool("foo__bar"), "foo_bar");
        assert_eq!(reduce_tool("foo____bar"), "foo_bar");
        assert_eq!(reduce_tool("foo_bar"), "foo_bar");
        assert_eq!(reduce_tool("__lead"), "_lead");
        assert_eq!(reduce_tool("trail__"), "trail_");
        assert_eq!(reduce_tool("a_b_c"), "a_b_c");
    }

    #[test]
    fn separator_is_never_reduced() {
        let mut names = PublicNames::new();
        let public = names.publish("a", "b__c", None, "__").unwrap();
        assert_eq!(public, "a__b_c");
    }

    #[test]
    fn alias_applies_before_reduction() {
        let mut names = PublicNames::new();
        let public = names.publish("a", "b__c", Some("x__y"), "__").unwrap();
        assert_eq!(public, "a__x_y");
        assert_eq!(names.resolve("a__x_y").unwrap().tool, "b__c");
    }

    #[test]
    fn reduction_collision_is_reported_with_both_sides() {
        let mut names = PublicNames::new();
        names.publish("foo", "bar__baz", None, "__").unwrap();
        let err = names.publish("foo", "bar_baz", None, "__").unwrap_err();
        assert_eq!(err.public, "foo__bar_baz");
        assert_eq!(err.first.tool, "bar__baz");
        assert_eq!(err.second.tool, "bar_baz");
        assert!(err.to_string().contains("foo:bar__baz"));
        assert!(err.to_string().contains("foo:bar_baz"));
    }

    #[test]
    fn rebuild_drops_removed_tools_and_reports_hidden_collisions() {
        let mut names = PublicNames::new();
        names
            .rebuild(
                &[
                    ("a".into(), "x__y".into(), None),
                    ("a".into(), "x_y".into(), None),
                ],
                "__",
            )
            .unwrap_err();

        names
            .rebuild(&[("a".into(), "x__y".into(), None)], "__")
            .unwrap();
        assert_eq!(names.internal_for("a__x_y", "__").unwrap(), "a__x__y");
        names.rebuild(&[], "__").unwrap();
        assert!(names.internal_for("a__x_y", "__").is_none());
    }

    #[test]
    fn same_tool_in_different_backends_does_not_collide() {
        let mut names = PublicNames::new();
        assert!(names.publish("a", "ping", None, "__").is_ok());
        assert!(names.publish("b", "ping", None, "__").is_ok());
        assert_eq!(names.len(), 2);
    }

    #[test]
    fn meta_tools_are_flat_and_reserved() {
        for name in META {
            assert!(is_meta(name));
            assert!(!name.contains("__"));
        }
        assert!(is_meta("execute"));
        assert!(!is_meta("proxy/search"));
    }
}
