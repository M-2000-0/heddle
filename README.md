# heddle

[![CI](https://github.com/M-2000-0/heddle/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/M-2000-0/heddle/actions/workflows/ci.yml)

`heddle` is a small, dependency-free dependency resolver for Rust whose second
job is to say *why* a resolution failed. Instead of a bare "could not resolve
dependency tree", it returns the chain of requirements that made the request
impossible.

Picking a version set is the describable-but-hard part of package management (it
is NP-hard in general). The part people actually get stuck on is the failure
message: the resolver already knew which two requirements collided, and `heddle`
is built so it can hand that back.

## What it does

- `Version` — a three-component, ordered, `Display`-able version number.
- `Range` — a set of versions held as a **union of disjoint intervals**, with
  real set algebra: intersection, union, emptiness and containment, plus a
  canonical rendering.
- `Registry` — packages, their published versions, and the dependencies each
  version declares; `Root` for what the project itself asks for.
- `Solver` — newest-version-first backtracking that propagates requirements
  forward and returns either a complete assignment or a `Conflict`.
- `Conflict` — a derivation chain assembled from the search, not a hand-written
  sentence.

Ranges read the way you would write them: `^1.2.0`, `>=2.0.0 <3.0.0`, `=1.4.2`,
`*`; whitespace means intersection and `||` means union. `^1.2.0` canonically
prints as `>=1.2.0 <2.0.0`. Because ranges are intervals, "do these two
requirements overlap?" is answered by arithmetic rather than by exhausting the
published versions one by one.

## Example failure

```
could not resolve `b`:
  root requires a ^2.0.0
  a 2.0.0 requires b >=3.0.0
  root requires c ^1.0.0
  c 1.0.0 requires b <3.0.0
  these requirements are incompatible: nothing satisfies all of them (combined: <empty>)
```

Every line is a requirement that was live in the search state when the branch
died; none of it is reconstructed after the fact.

## How it works

- **Requirements remember where they came from.** Each carries its source
  (`root` or `name version`), so a failure is unwound from the state that
  actually failed.
- **Deterministic by construction.** Packages are visited in `BTreeMap` order
  and candidates are tried newest-first, so identical inputs always produce the
  same resolution and the same error text.
- **The most specific failure wins.** When every candidate under a package
  fails, the solver keeps the conflict with the longest derivation chain — the
  one that names the real culprit instead of the first branch it happened to
  try.
- **Cycles terminate.** Provenance unwinding stops at a package it has already
  seen, and the search assigns each package at most once per branch, so a
  dependency cycle cannot loop forever.

## What it does not do

- **No CDCL and no clause learning.** This is plain backtracking; what it
  propagates forward is version requirements, not learned clauses. "PubGrub
  style" applies only to explaining failures with a derivation chain.
- No manifest loader — registries are built in code.
- No differential testing against real npm/Cargo manifests, and no lockfile
  output.
- A semver subset: no pre-release or build metadata, no `~`, and no wildcards
  beyond `*`.

## Use it

```rust
use heddle::{Package, Registry, Root, Solver, Version};

let mut registry = Registry::new();
registry.add(Package::new("a", vec![Version::parse("1.0.0").unwrap()]));
let solution = Solver::new(&registry)
    .solve_one(&Root::parse("a", ">=1.0.0").unwrap())
    .unwrap();
assert_eq!(solution["a"], Version::parse("1.0.0").unwrap());
```

## Tests

`cargo test` runs 15 tests, in two layers.

The range unit tests exercise caret and comparator parsing, canonical display,
intersection (including two upper bounds on the *same* version, where only the
tighter one should survive), disjoint ranges collapsing to empty, containment,
and union merging of touching bounds.

The resolver integration tests cover newest-version preference, one- and
two-level backtracking, a dependency shared by two dependents with overlapping
constraints, a mutual dependency cycle that must still terminate, and the exact
wording of three different failure modes.

MIT licensed.
