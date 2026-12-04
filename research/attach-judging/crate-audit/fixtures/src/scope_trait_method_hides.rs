//! A scope has no methods of its own, but it implements `Debug` (for a parent that does), and a
//! method of a trait that the scope implements is found on the scope before the parent is asked,
//! once that trait is in scope. Here the parent has a method of its own named `fmt`. Control:
//! `std::fmt::Debug` is not imported, and `scope.fmt()` is the method of the parent. Rejected:
//! with the trait imported, the same call means `Debug::fmt` of the scope. `Rc` behaves the same.

use di::Scope;

#[cfg(feature = "scope_trait_method_hides")]
use std::fmt::Debug;

#[derive(Debug)]
pub struct Stamp(pub u8);

impl Stamp {
    pub fn fmt(&self) -> &'static str {
        "the fmt of the parent"
    }
}

pub fn through_the_scope(stamp: &Scope<Stamp>) -> &'static str {
    stamp.fmt()
}
