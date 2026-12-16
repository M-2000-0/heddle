//! Version ranges as a union of disjoint intervals, with set algebra.

use std::cmp::Ordering;
use std::fmt;

use crate::version::Version;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bound {
    Unbounded,
    Included(Version),
    Excluded(Version),
}

/// Bounds order by the version they sit on; at equal versions inclusive sorts
/// first and `Unbounded` sorts lowest, which is exactly lower-bound order.
impl Ord for Bound {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Bound::Unbounded, Bound::Unbounded) => Ordering::Equal,
            (Bound::Unbounded, _) => Ordering::Less,
            (_, Bound::Unbounded) => Ordering::Greater,
            (Bound::Included(a) | Bound::Excluded(a), Bound::Included(b) | Bound::Excluded(b)) => {
                a.cmp(b).then_with(|| match (self, other) {
                    (Bound::Included(_), Bound::Excluded(_)) => Ordering::Less,
                    (Bound::Excluded(_), Bound::Included(_)) => Ordering::Greater,
                    _ => Ordering::Equal,
                })
            }
        }
    }
}

impl PartialOrd for Bound {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Interval {
    lower: Bound,
    upper: Bound,
}

/// A set of versions: sorted, disjoint, non-empty intervals.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Range {
    intervals: Vec<Interval>,
}

impl Range {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn full() -> Self {
        Self::from_intervals(vec![Interval { lower: Bound::Unbounded, upper: Bound::Unbounded }])
    }

    pub fn is_empty(&self) -> bool {
        self.intervals.is_empty()
    }

    pub fn contains(&self, version: &Version) -> bool {
        self.intervals.iter().any(|iv| {
            let above = match iv.lower {
                Bound::Unbounded => true,
                Bound::Included(v) => version >= &v,
                Bound::Excluded(v) => version > &v,
            };
            let below = match iv.upper {
                Bound::Unbounded => true,
                Bound::Included(v) => version <= &v,
                Bound::Excluded(v) => version < &v,
            };
            above && below
        })
    }

    pub fn intersection(&self, other: &Range) -> Range {
        let mut out = Vec::new();
        for a in &self.intervals {
            for b in &other.intervals {
                let lower = a.lower.max(b.lower);
                let upper = if upper_cmp(a.upper, b.upper) == Ordering::Less { a.upper } else { b.upper };
                let iv = Interval { lower, upper };
                if !interval_is_empty(&iv) {
                    out.push(iv);
                }
            }
        }
        Self::from_intervals(out)
    }

    pub fn union(&self, other: &Range) -> Range {
        let mut all = self.intervals.clone();
        all.extend_from_slice(&other.intervals);
        Self::from_intervals(all)
    }

    /// Parse `"^1.2.0"`, `">=2.0.0 <3.0.0"`, `"=1.4.2"` or `"*"`. Tokens in a
    /// clause intersect each other; clauses separated by `||` are unioned.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut out = Self::empty();
        for clause in spec.split("||") {
            if clause.trim().is_empty() {
                return Err(format!("invalid range {spec:?}: empty clause"));
            }
            let mut part = Self::full();
            for token in clause.split_whitespace() {
                part = part.intersection(&comparator(token)?);
            }
            out = out.union(&part);
        }
        Ok(out)
    }

    fn from_intervals(mut intervals: Vec<Interval>) -> Self {
        intervals.retain(|iv| !interval_is_empty(iv));
        intervals.sort_unstable();
        let mut merged: Vec<Interval> = Vec::new();
        for iv in intervals {
            match merged.last_mut() {
                Some(last) if joins(last.upper, iv.lower) => {
                    last.upper = max_upper(last.upper, iv.upper)
                }
                _ => merged.push(iv),
            }
        }
        Self { intervals: merged }
    }
}

fn comparator(token: &str) -> Result<Range, String> {
    let bounds = if let Some(rest) = token.strip_prefix('^') {
        let v = Version::parse(rest)?;
        // The ceiling is where the first non-zero component changes. If that
        // bump would overflow `u64` we carry into the next component; past the
        // last component there is no representable ceiling left.
        let upper = if v.major > 0 {
            v.major
                .checked_add(1)
                .map_or(Bound::Unbounded, |n| Bound::Excluded(Version::new(n, 0, 0)))
        } else if v.minor > 0 {
            v.minor.checked_add(1).map_or(
                Bound::Excluded(Version::new(1, 0, 0)),
                |n| Bound::Excluded(Version::new(0, n, 0)),
            )
        } else {
            v.patch.checked_add(1).map_or(
                Bound::Excluded(Version::new(0, 1, 0)),
                |n| Bound::Excluded(Version::new(0, 0, n)),
            )
        };
        (Bound::Included(v), upper)
    } else if token == "*" {
        (Bound::Unbounded, Bound::Unbounded)
    } else if let Some(rest) = token.strip_prefix(">=") {
        (Bound::Included(Version::parse(rest)?), Bound::Unbounded)
    } else if let Some(rest) = token.strip_prefix("<=") {
        (Bound::Unbounded, Bound::Included(Version::parse(rest)?))
    } else if let Some(rest) = token.strip_prefix('>') {
        (Bound::Excluded(Version::parse(rest)?), Bound::Unbounded)
    } else if let Some(rest) = token.strip_prefix('<') {
        (Bound::Unbounded, Bound::Excluded(Version::parse(rest)?))
    } else {
        let v = Version::parse(token.strip_prefix('=').unwrap_or(token))?;
        (Bound::Included(v), Bound::Included(v))
    };
    Ok(Range::from_intervals(vec![Interval { lower: bounds.0, upper: bounds.1 }]))
}

/// Compare bounds as upper endpoints, where `Unbounded` is largest and, at the
/// same version, an inclusive bound reaches further than an exclusive one.
fn upper_cmp(a: Bound, b: Bound) -> Ordering {
    match (a, b) {
        (Bound::Unbounded, Bound::Unbounded) => Ordering::Equal,
        (Bound::Unbounded, _) => Ordering::Greater,
        (_, Bound::Unbounded) => Ordering::Less,
        (Bound::Included(x), Bound::Included(y)) | (Bound::Excluded(x), Bound::Excluded(y)) => {
            x.cmp(&y)
        }
        (Bound::Included(x), Bound::Excluded(y)) => x.cmp(&y).then(Ordering::Greater),
        (Bound::Excluded(x), Bound::Included(y)) => x.cmp(&y).then(Ordering::Less),
    }
}

/// True when one interval's upper end and the next one's lower end leave no gap.
fn joins(upper: Bound, lower: Bound) -> bool {
    let (Bound::Included(hi) | Bound::Excluded(hi)) = upper else {
        return true; // an unbounded upper reaches every version above.
    };
    let (Bound::Included(lo) | Bound::Excluded(lo)) = lower else {
        return true; // an unbounded lower reaches every version below.
    };
    match hi.cmp(&lo) {
        Ordering::Greater => true,
        Ordering::Less => false,
        // Same version: they still touch unless both bounds exclude it.
        Ordering::Equal => {
            !(matches!(upper, Bound::Excluded(_)) && matches!(lower, Bound::Excluded(_)))
        }
    }
}

fn max_upper(a: Bound, b: Bound) -> Bound {
    match upper_cmp(a, b) {
        Ordering::Less => b,
        Ordering::Greater => a,
        Ordering::Equal if matches!(b, Bound::Included(_)) => b,
        Ordering::Equal => a,
    }
}

fn interval_is_empty(iv: &Interval) -> bool {
    match (iv.lower, iv.upper) {
        (Bound::Unbounded, _) | (_, Bound::Unbounded) => false,
        (Bound::Included(l), Bound::Included(u)) => l > u,
        (Bound::Included(l), Bound::Excluded(u)) => l >= u,
        (Bound::Excluded(l), Bound::Included(u)) | (Bound::Excluded(l), Bound::Excluded(u)) => {
            l >= u
        }
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.intervals.is_empty() {
            return f.write_str("<empty>");
        }
        let parts: Vec<String> = self.intervals.iter().map(interval_text).collect();
        f.write_str(&parts.join(" || "))
    }
}

fn interval_text(iv: &Interval) -> String {
    if let (Bound::Included(l), Bound::Included(u)) = (iv.lower, iv.upper) {
        if l == u {
            return format!("={l}");
        }
    }
    let lower = match iv.lower {
        Bound::Unbounded => None,
        Bound::Included(v) => Some(format!(">={v}")),
        Bound::Excluded(v) => Some(format!(">{v}")),
    };
    let upper = match iv.upper {
        Bound::Unbounded => None,
        Bound::Included(v) => Some(format!("<={v}")),
        Bound::Excluded(v) => Some(format!("<{v}")),
    };
    match (lower, upper) {
        (None, None) => "*".to_string(),
        (Some(l), Some(u)) => format!("{l} {u}"),
        (Some(one), None) | (None, Some(one)) => one,
    }
}

#[cfg(test)]
mod tests {
    use super::Range;
    use crate::version::Version;

    fn r(text: &str) -> Range {
        Range::parse(text).unwrap()
    }

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn parses_caret_comparators_exact_and_union() {
        assert_eq!(r("^1.2.0").to_string(), ">=1.2.0 <2.0.0");
        assert_eq!(r("=1.4.2"), r("1.4.2"));
        assert_eq!(r("^0.2.3").to_string(), ">=0.2.3 <0.3.0");
        assert_eq!(r(">=1.0.0 <2.0.0 || >=3.0.0").to_string(), ">=1.0.0 <2.0.0 || >=3.0.0");
        assert!(Range::parse("^1.2").is_err() && Range::parse("").is_err());
    }

    #[test]
    fn intersection_narrows_and_disjoint_is_empty() {
        let overlap = r("^1.2.0").intersection(&r(">=1.5.0"));
        assert_eq!(overlap.to_string(), ">=1.5.0 <2.0.0");
        assert_eq!(overlap, r(">=1.5.0 <2.0.0"));
        let disjoint = r("^1.2.0").intersection(&r("^2.0.0"));
        assert!(disjoint.is_empty());
        assert_eq!(disjoint.to_string(), "<empty>");
    }

    #[test]
    fn contains_union_and_version_ordering() {
        let caret = r("^1.2.0");
        assert!(caret.contains(&v("1.2.0")) && caret.contains(&v("1.9.9")));
        assert!(!caret.contains(&v("2.0.0")) && !caret.contains(&v("1.1.9")));
        assert!(v("1.10.0") > v("1.9.9") && Version::parse("1.2.x").is_err());
        assert_eq!(r("<1.0.0").union(&r(">=1.0.0")).to_string(), "*");
        let split = r("<2.0.0").union(&r(">=3.0.0"));
        assert_eq!(split.to_string(), "<2.0.0 || >=3.0.0");
        assert!(!split.contains(&v("2.5.0")));
    }

    #[test]
    fn intersection_keeps_the_tighter_of_two_uppers_at_one_version() {
        // `<=1.0.0` admits 1.0.0 but `<1.0.0` does not, so their intersection
        // must behave like `<1.0.0` regardless of argument order.
        assert!(r("<=1.0.0").contains(&v("1.0.0")));
        assert_eq!(r("<=1.0.0").intersection(&r("<1.0.0")).to_string(), "<1.0.0");
        assert_eq!(r("<1.0.0").intersection(&r("<=1.0.0")).to_string(), "<1.0.0");
        assert!(!r("<=1.0.0").intersection(&r("<1.0.0")).contains(&v("1.0.0")));
        // The mirror image on the lower end must keep the tighter `>1.0.0`.
        assert_eq!(r(">=1.0.0").intersection(&r(">1.0.0")).to_string(), ">1.0.0");
    }

    #[test]
    fn union_merges_a_touching_inclusive_and_exclusive_boundary() {
        // `<1.0.0` ends just below 1.0.0 and `>=1.0.0` starts at it: no gap,
        // so the union is the whole line, not two intervals.
        assert_eq!(r("<1.0.0").union(&r(">=1.0.0")).to_string(), "*");
        assert_eq!(r("<=1.0.0").union(&r(">1.0.0")).to_string(), "*");
        // Two exclusive bounds that meet at the same version leave it out.
        let holed = r("<1.0.0").union(&r(">1.0.0"));
        assert_eq!(holed.to_string(), "<1.0.0 || >1.0.0");
        assert!(!holed.contains(&v("1.0.0")));
    }

    #[test]
    fn caret_ceiling_does_not_overflow_large_components() {
        // A caret bump that would exceed u64 must not panic; it simply has no
        // representable ceiling, so the upper end stays unbounded.
        assert_eq!(
            r("^18446744073709551615.0.0").to_string(),
            ">=18446744073709551615.0.0"
        );
        assert!(r("^18446744073709551615.0.0").contains(&v("18446744073709551615.9.9")));
        // Carrying past the last minor/patch still excludes the next component.
        assert_eq!(r("^0.0.18446744073709551615").to_string(), ">=0.0.18446744073709551615 <0.1.0");
    }
}
