//! heddle: a small dependency resolver whose failures are explained.
//!
//! The algorithm is newest-version-first backtracking with forward propagation
//! of version requirements. It deliberately does **not** implement PubGrub
//! clause learning or CDCL unit propagation; "PubGrub style" here refers only
//! to reporting failures as a derivation chain of who required what.

mod conflict;
mod model;
mod range;
mod solver;
mod version;

pub use conflict::{Cause, Conflict, Source};
pub use model::{Dep, Package, Registry, Root};
pub use range::Range;
pub use solver::{Solution, Solver};
pub use version::Version;
