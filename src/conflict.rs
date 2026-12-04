//! Conflict reports: the requirement chain that led to the dead end.

use std::fmt;

use crate::{Range, Version};

/// One requirement in the chain, e.g. `root requires a ^2.0.0`.
#[derive(Clone, Debug)]
pub struct Source {
    /// `"root"` or a released version such as `"a 2.0.0"`.
    pub from: String,
    pub target: String,
    pub spec: String,
    pub range: Range,
}

impl Source {
    pub(crate) fn new(
        from: impl Into<String>,
        target: impl Into<String>,
        spec: impl Into<String>,
        range: Range,
    ) -> Self {
        Self { from: from.into(), target: target.into(), spec: spec.into(), range }
    }
}

/// Why resolution stopped at a package.
#[derive(Clone, Debug)]
pub enum Cause {
    UnknownPackage,
    /// The accumulated requirements have an empty intersection.
    EmptyIntersection,
    /// The requirements could be met in principle, but nothing published fits.
    NoMatchingVersion { available: Vec<Version> },
    /// A version was picked earlier and a later requirement excludes it.
    SelectedVersionIncompatible(Version),
}

/// Why resolution failed: a derivation chain rather than "no solution".
#[derive(Clone, Debug)]
pub struct Conflict {
    pub package: String,
    pub cause: Cause,
    /// Requirements that pulled in the next one, ending on `package`.
    pub sources: Vec<Source>,
    /// Intersection of every requirement on `package`.
    pub combined: Range,
}

impl Conflict {
    pub(crate) fn new(
        package: String,
        cause: Cause,
        sources: Vec<Source>,
        combined: Range,
    ) -> Self {
        Self { package, cause, sources, combined }
    }
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lines = vec![format!("could not resolve `{}`:", self.package)];
        lines.extend(self.sources.iter().map(|s| format!("  {} requires {} {}", s.from, s.target, s.spec)));
        lines.push(match &self.cause {
            Cause::UnknownPackage => format!("  no package named `{}` is known", self.package),
            Cause::EmptyIntersection => format!(
                "  these requirements are incompatible: nothing satisfies all of them (combined: {})",
                self.combined
            ),
            Cause::NoMatchingVersion { available } if available.is_empty() => {
                format!("  no version of `{}` is published, but {} is required", self.package, self.combined)
            }
            Cause::NoMatchingVersion { available } => format!(
                "  no published version of `{}` is in {} (available: {})",
                self.package,
                self.combined,
                list(available)
            ),
            Cause::SelectedVersionIncompatible(v) => format!(
                "  but {} {} was selected before the requirement appeared",
                self.package, v
            ),
        });
        f.write_str(&lines.join("\n"))
    }
}

fn list(versions: &[Version]) -> String {
    versions.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}

impl std::error::Error for Conflict {}
