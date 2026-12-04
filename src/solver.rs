//! Newest-version-first backtracking with forward propagation of requirements.
//!
//! No clause learning: a failing branch simply unwinds, but the requirements
//! active on it stay attached to each package, so a failure can be printed as
//! a derivation chain instead of a bare "no solution".

use std::collections::{BTreeMap, BTreeSet};

use crate::conflict::{Cause, Conflict, Source};
use crate::{Range, Registry, Root, Version};

/// A full assignment: every required package names one version.
pub type Solution = BTreeMap<String, Version>;

#[derive(Clone, Default)]
struct State {
    assignments: BTreeMap<String, Version>,
    /// Requirements per package, in the order they were introduced.
    reqs: BTreeMap<String, Vec<Source>>,
}

impl State {
    fn combined(&self, name: &str) -> Range {
        self.reqs[name].iter().fold(Range::full(), |acc, s| acc.intersection(&s.range))
    }
}

pub struct Solver<'a> {
    registry: &'a Registry,
}

impl<'a> Solver<'a> {
    pub fn new(registry: &'a Registry) -> Self {
        Self { registry }
    }

    /// Resolve one top-level requirement.
    pub fn solve_one(&self, root: &Root) -> Result<Solution, Conflict> {
        self.solve(std::slice::from_ref(root))
    }

    /// Resolve all top-level requirements together.
    pub fn solve(&self, roots: &[Root]) -> Result<Solution, Conflict> {
        let mut state = State::default();
        for root in roots {
            let source = Source::new("root", root.name.clone(), root.spec.clone(), root.range.clone());
            state.reqs.entry(root.name.clone()).or_default().push(source);
        }
        self.search(state)
    }

    fn search(&self, state: State) -> Result<Solution, Conflict> {
        // Propagate: requirements must still overlap, and earlier picks must
        // still fit the requirements added since.
        for name in state.reqs.keys() {
            let combined = state.combined(name);
            let cause = if combined.is_empty() {
                Some(Cause::EmptyIntersection)
            } else {
                match state.assignments.get(name) {
                    Some(v) if !combined.contains(v) => Some(Cause::SelectedVersionIncompatible(*v)),
                    _ => None,
                }
            };
            if let Some(cause) = cause {
                let sources = derivation(name, &state);
                return Err(Conflict::new(name.clone(), cause, sources, combined));
            }
        }

        // Pick one unresolved package; BTreeMap order keeps this deterministic.
        let next = state.reqs.keys().find(|n| !state.assignments.contains_key(*n)).cloned();
        let Some(name) = next else {
            return Ok(state.assignments);
        };
        let combined = state.combined(&name);
        let Some(package) = self.registry.get(&name) else {
            let sources = derivation(&name, &state);
            return Err(Conflict::new(name, Cause::UnknownPackage, sources, combined));
        };

        // Newest candidate first; each one is a backtracking alternative.
        let mut candidates: Vec<Version> = package
            .versions
            .iter()
            .copied()
            .filter(|v| combined.contains(v))
            .collect();
        candidates.sort_unstable_by(|a, b| b.cmp(a));
        if candidates.is_empty() {
            let cause = Cause::NoMatchingVersion { available: package.versions.clone() };
            let sources = derivation(&name, &state);
            return Err(Conflict::new(name, cause, sources, combined));
        }

        let mut best: Option<Conflict> = None;
        for candidate in candidates {
            let mut branch = state.clone();
            branch.assignments.insert(name.clone(), candidate);
            for dep in package.deps_for(candidate) {
                let from = format!("{name} {candidate}");
                let source = Source::new(from, dep.name.clone(), dep.spec.clone(), dep.range.clone());
                branch.reqs.entry(dep.name.clone()).or_default().push(source);
            }
            match self.search(branch) {
                Ok(solution) => return Ok(solution),
                // Prefer the longest chain: the most specific explanation.
                Err(conflict) => {
                    if best.as_ref().is_none_or(|b| conflict.sources.len() >= b.sources.len()) {
                        best = Some(conflict);
                    }
                }
            }
        }
        Err(best.expect("candidate list was non-empty"))
    }
}

/// Unwind provenance so the report reads root -> ... -> conflicting package.
fn derivation(name: &str, state: &State) -> Vec<Source> {
    fn walk(
        name: &str,
        state: &State,
        out: &mut Vec<Source>,
        seen: &mut BTreeSet<String>,
        stack: &mut BTreeSet<String>,
    ) {
        if !stack.insert(name.to_string()) {
            return; // requirement cycle: stop unwinding here
        }
        for source in state.reqs.get(name).map_or(&[][..], Vec::as_slice) {
            let origin = source.from.split(' ').next().unwrap_or("root");
            if origin != "root" && origin != name && state.reqs.contains_key(origin) {
                walk(origin, state, out, seen, stack);
            }
            if seen.insert(format!("{}|{}|{}", source.from, source.target, source.spec)) {
                out.push(source.clone());
            }
        }
        stack.remove(name);
    }

    let (mut out, mut seen, mut stack) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
    walk(name, state, &mut out, &mut seen, &mut stack);
    out
}
