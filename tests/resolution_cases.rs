//! End-to-end behaviour: preference order, backtracking, diamonds, and the
//! content of failure explanations.

use heddle::{Dep, Package, Registry, Root, Solver, Version};

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn pkg(name: &str, versions: &[&str]) -> Package {
    Package::new(name, versions.iter().map(|s| v(s)).collect())
}

fn dep(name: &str, spec: &str) -> Dep {
    Dep::parse(name, spec).unwrap()
}

fn registry(packages: Vec<Package>) -> Registry {
    let mut registry = Registry::new();
    for package in packages {
        registry.add(package);
    }
    registry
}

fn root(name: &str, spec: &str) -> Root {
    Root::parse(name, spec).unwrap()
}

#[test]
fn newest_version_is_preferred() {
    let registry = registry(vec![pkg("a", &["1.0.0", "1.2.0"])]);
    let solution = Solver::new(&registry).solve_one(&root("a", ">=1.0.0")).unwrap();
    assert_eq!(solution["a"], v("1.2.0"));
    assert_eq!(solution.len(), 1);
}

#[test]
fn backtracks_when_newest_version_is_impossible() {
    // a@2.0.0 needs b>=3, but b only ships 2.0.0, so a@1.0.0 must win.
    let registry = registry(vec![
        pkg("a", &["1.0.0", "2.0.0"]).with_deps(v("2.0.0"), vec![dep("b", ">=3.0.0")]),
        pkg("b", &["2.0.0"]),
    ]);
    let solution = Solver::new(&registry).solve_one(&root("a", ">=1.0.0")).unwrap();
    assert_eq!(solution["a"], v("1.0.0"));
    assert_eq!(solution.len(), 1, "a@1.0.0 has no dependencies");
}

#[test]
fn unsatisfiable_report_names_packages_and_ranges() {
    // a@2.0.0 wants b>=3; c@1.0.0 wants b<3; b@3.0.0 cannot satisfy both.
    let registry = registry(vec![
        pkg("a", &["2.0.0"]).with_deps(v("2.0.0"), vec![dep("b", ">=3.0.0")]),
        pkg("c", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("b", "<3.0.0")]),
        pkg("b", &["2.0.0", "3.0.0"]),
    ]);
    let error = Solver::new(&registry)
        .solve(&[root("a", "^2.0.0"), root("c", "^1.0.0")])
        .unwrap_err();
    let message = error.to_string();
    assert_eq!(error.package, "b");
    assert!(message.contains("root requires a ^2.0.0"), "{message}");
    assert!(message.contains("a 2.0.0 requires b >=3.0.0"), "{message}");
    assert!(message.contains("c 1.0.0 requires b <3.0.0"), "{message}");
    assert!(message.contains("incompatible"), "{message}");
}

#[test]
fn diamond_with_compatible_overlap_resolves() {
    // a wants c^1.0.0, b wants c>=1.2.0; c@1.2.0 satisfies both.
    let registry = registry(vec![
        pkg("a", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("c", "^1.0.0")]),
        pkg("b", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("c", ">=1.2.0")]),
        pkg("c", &["1.0.0", "1.2.0", "2.0.0"]),
    ]);
    let solution = Solver::new(&registry)
        .solve(&[root("a", "^1.0.0"), root("b", "^1.0.0")])
        .unwrap();
    assert_eq!(solution["a"], v("1.0.0"));
    assert_eq!(solution["b"], v("1.0.0"));
    assert_eq!(solution["c"], v("1.2.0"));
}

#[test]
fn diamond_with_incompatible_overlap_explains_itself() {
    // Same shape, but b wants c^2.0.0: no shared c exists.
    let registry = registry(vec![
        pkg("a", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("c", "^1.0.0")]),
        pkg("b", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("c", "^2.0.0")]),
        pkg("c", &["1.0.0", "2.0.0"]),
    ]);
    let error = Solver::new(&registry)
        .solve(&[root("a", "^1.0.0"), root("b", "^1.0.0")])
        .unwrap_err();
    let message = error.to_string();
    assert!(message.contains("a 1.0.0 requires c ^1.0.0"), "{message}");
    assert!(message.contains("b 1.0.0 requires c ^2.0.0"), "{message}");
    assert!(message.contains("incompatible"), "{message}");
    assert!(message.contains("combined: <empty>"), "{message}");
}

#[test]
fn missing_dependency_is_reported_with_its_requirement() {
    let registry = registry(vec![
        pkg("a", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("ghost", "^2.0.0")]),
    ]);
    let error = Solver::new(&registry).solve_one(&root("a", "^1.0.0")).unwrap_err();
    let message = error.to_string();
    assert!(message.contains("a 1.0.0 requires ghost ^2.0.0"), "{message}");
    assert!(message.contains("no package named `ghost`"), "{message}");
}

#[test]
fn shared_dependency_takes_the_tighter_of_two_upper_bounds() {
    // Two dependents constrain `c` with `<=2.0.0` and `<2.0.0`. Their
    // intersection excludes 2.0.0, so the resolver must fall back to c 1.0.0
    // rather than reporting success with a version one dependent forbade.
    let registry = registry(vec![
        pkg("a", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("c", "<=2.0.0")]),
        pkg("d", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("c", "<2.0.0")]),
        pkg("c", &["1.0.0", "2.0.0"]),
    ]);
    let solution = Solver::new(&registry)
        .solve(&[root("a", "^1.0.0"), root("d", "^1.0.0")])
        .unwrap();
    assert_eq!(solution["c"], v("1.0.0"));
}

#[test]
fn resolves_a_mutual_dependency_without_looping() {
    // a@1.0.0 needs b^1.0.0 and b@1.0.0 needs a^1.0.0: a cycle that still has
    // a consistent assignment, so the search must terminate with a solution.
    let registry = registry(vec![
        pkg("a", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("b", "^1.0.0")]),
        pkg("b", &["1.0.0"]).with_deps(v("1.0.0"), vec![dep("a", "^1.0.0")]),
    ]);
    let solution = Solver::new(&registry).solve_one(&root("a", "^1.0.0")).unwrap();
    assert_eq!(solution["a"], v("1.0.0"));
    assert_eq!(solution["b"], v("1.0.0"));
}

#[test]
fn backtracks_two_levels_to_find_a_solution() {
    // a@2 needs b^2, b@2 needs c^2, but only c@1 exists; the resolver must
    // unwind both a and b to land on a@1 / b@1 / c@1.
    let registry = registry(vec![
        pkg("a", &["1.0.0", "2.0.0"])
            .with_deps(v("1.0.0"), vec![dep("b", "^1.0.0")])
            .with_deps(v("2.0.0"), vec![dep("b", "^2.0.0")]),
        pkg("b", &["1.0.0", "2.0.0"])
            .with_deps(v("1.0.0"), vec![dep("c", "^1.0.0")])
            .with_deps(v("2.0.0"), vec![dep("c", "^2.0.0")]),
        pkg("c", &["1.0.0"]),
    ]);
    let solution = Solver::new(&registry).solve_one(&root("a", ">=1.0.0")).unwrap();
    assert_eq!(solution["a"], v("1.0.0"));
    assert_eq!(solution["b"], v("1.0.0"));
    assert_eq!(solution["c"], v("1.0.0"));
}
