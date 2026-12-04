//! Registry model: packages, per-version dependencies, root requirements.

use std::collections::BTreeMap;

use crate::{Range, Version};

/// One requirement; `spec` keeps the user-facing text so reports can quote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dep {
    pub name: String,
    pub range: Range,
    pub spec: String,
}

impl Dep {
    pub fn new(name: impl Into<String>, range: Range) -> Self {
        let spec = range.to_string();
        Self { name: name.into(), range, spec }
    }

    pub fn parse(name: impl Into<String>, spec: &str) -> Result<Self, String> {
        Ok(Self { name: name.into(), range: Range::parse(spec)?, spec: spec.trim().into() })
    }
}

/// A package with its published versions and per-version dependencies.
#[derive(Clone, Debug)]
pub struct Package {
    pub name: String,
    pub versions: Vec<Version>,
    pub deps: BTreeMap<Version, Vec<Dep>>,
}

impl Package {
    pub fn new(name: impl Into<String>, versions: Vec<Version>) -> Self {
        Self { name: name.into(), versions, deps: BTreeMap::new() }
    }

    /// Attach the dependencies that `version` declares.
    pub fn with_deps(mut self, version: Version, deps: Vec<Dep>) -> Self {
        self.deps.insert(version, deps);
        self
    }

    pub fn deps_for(&self, version: Version) -> &[Dep] {
        self.deps.get(&version).map_or(&[], Vec::as_slice)
    }
}

/// Every known package, keyed by name.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    packages: BTreeMap<String, Package>,
}

impl Registry {
    pub fn new() -> Self { Self::default() }

    pub fn add(&mut self, package: Package) {
        self.packages.insert(package.name.clone(), package);
    }

    pub fn get(&self, name: &str) -> Option<&Package> { self.packages.get(name) }
}

/// A top-level requirement: what the project itself depends on.
#[derive(Clone, Debug)]
pub struct Root {
    pub name: String,
    pub range: Range,
    pub spec: String,
}

impl Root {
    pub fn new(name: impl Into<String>, range: Range) -> Self {
        let spec = range.to_string();
        Self { name: name.into(), range, spec }
    }

    pub fn parse(name: impl Into<String>, spec: &str) -> Result<Self, String> {
        Ok(Self { name: name.into(), range: Range::parse(spec)?, spec: spec.trim().into() })
    }
}
