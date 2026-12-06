# heddle

[![CI](https://github.com/M-2000-0/heddle/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/M-2000-0/heddle/actions/workflows/ci.yml)

Rust · ~770 lines including tests · no dependencies

A dependency resolver with explanations: when it cannot solve, it names the packages and ranges that forced the conflict.

**The failure it prevents:** the "could not resolve dependency tree" wall of text. Resolution is NP-hard, but the part users feel is not the search — it is not knowing why the search failed.

## What it does

- `Version` (`1.2.3`) with ordering and display.
- Ranges as a union of intervals: `^1.2.0`, `>=2.0.0 <3.0.0`, `=1.4.2`, `*`, whitespace for intersection, `||` for union. Full intersection, union, emptiness and containment, with canonical printing (`^1.2.0` prints as `>=1.2.0 <2.0.0`).
- Registry model: a package, its published versions, and per-version dependencies; root requirements are a package plus a range.
- Solver: newest-version-first backtracking with forward propagation of requirements. Returns a full `BTreeMap<String, Version>` assignment or a `Conflict`.
- Conflicts carry a derivation chain built from the search, not a hand-written string:

```
could not resolve `b`:
  root requires a ^2.0.0
  a 2.0.0 requires b >=3.0.0
  root requires c ^1.0.0
  c 1.0.0 requires b <3.0.0
  these requirements are incompatible: nothing satisfies all of them (combined: <empty>)
```

## Design notes

- **Requirements carry their provenance.** Each one records where it came from (`root` or `name version`), so the explanation is unwound from the search state that actually failed — it is a record of what happened, not a message reconstructed afterwards.
- **Deterministic by construction.** Packages are visited in `BTreeMap` order and candidates are sorted newest-first, so identical inputs produce identical resolutions and identical error text. A resolver that explains conflicts has to be reproducible first.
- **When every candidate fails, report the most specific failure.** The solver keeps the conflict with the longest derivation chain, because that is the one that names the real culprit instead of the first branch it happened to try.
- **Ranges are unions of intervals**, so "is this intersection empty?" is an exact question with an exact answer — the conflict is detected by arithmetic, not by trying versions until they run out.
- **Requirement cycles** are handled where they appear: provenance unwinding stops at a repeated package instead of looping, and the message still prints what it has.

## What it does not do

- **No clause learning and no CDCL unit propagation.** The search is plain backtracking; what it propagates is version requirements forward to dependents. "PubGrub style" here refers only to explaining failures with a derivation chain.
- No manifest (TOML/JSON) loader; registries are built in code.
- No differential fixtures against real npm/cargo manifests, no lockfile output.
- Semver subset only: no pre-release/build metadata, no `~` ranges, no wildcards beyond `*`.

## Quickstart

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

`cargo test` runs 9 tests:

- Range/version unit tests: caret and comparator parsing, canonical display, intersection (`^1.2.0` ∩ `>=1.5.0` = `>=1.5.0 <2.0.0`), disjoint ranges intersecting to empty, containment, union merging.
- Solver integration tests: newest version preferred; backtracking to an older version when the newest is impossible; unsatisfiable case whose message names both packages and both incompatible ranges; diamond with compatible overlap resolves; diamond with incompatible overlap fails with an explanation; a missing dependency is reported together with the requirement that asked for it.

Status: passing — 9 tests on CI ([run history](https://github.com/M-2000-0/heddle/actions)).

---

Part of a ten-repo systems portfolio — [M-2000-0](https://github.com/M-2000-0). MIT licensed.
