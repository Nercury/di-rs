//! The same call where nothing expects a parent: it compiles, and what it binds is the
//! `&Scope<P>` again. The compiler says so in a lint that warns by default; this module denies
//! it to get the text. Control: the parent's `clone`, named. Rejected: `scope.clone()`.

use di::Scope;

#[derive(Clone)]
pub struct Tally {
    pub count: u32,
}

#[cfg(not(feature = "clone_through_shared_ref_lint"))]
pub fn count(scope: &Scope<Tally>) -> u32 {
    let copy = Tally::clone(scope);
    copy.count
}

#[cfg(feature = "clone_through_shared_ref_lint")]
#[deny(noop_method_call)]
pub fn count(scope: &Scope<Tally>) -> u32 {
    let copy = scope.clone();
    copy.count
}
