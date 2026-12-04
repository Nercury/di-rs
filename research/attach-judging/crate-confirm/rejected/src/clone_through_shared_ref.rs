//! The crate docs, base-crate role: "So `scope.clone()` clones the parent alone, without
//! children". The behaviour of a shared event holds its scope as `&Scope<P>`. Through that
//! reference `scope.clone()` is the `clone` of the reference: `Scope` is not `Clone`, `&Scope`
//! is, and it answers before the parent is asked. Control: the parent's `clone`, named.
//! Rejected: `scope.clone()` where a parent is expected.

use di::Scope;

#[derive(Clone)]
pub struct Tally {
    pub count: u32,
}

#[cfg(not(feature = "clone_through_shared_ref"))]
pub fn snapshot(scope: &Scope<Tally>) -> Tally {
    Tally::clone(scope)
}

#[cfg(feature = "clone_through_shared_ref")]
pub fn snapshot(scope: &Scope<Tally>) -> Tally {
    scope.clone()
}
