//! `min_specialization` (the subset considered sound) cannot express "if `T: Clone`": it only
//! allows specializing on traits marked `#[rustc_specialization_trait]`, and `Clone` is not one,
//! so the e_specialization pattern is rejected even with the gate.
//@ type: lib
//@ stable: error[E0658] "specialization is experimental"
//@ nightly: error[E0658] "specialization is experimental"
//@ nightly+gate: error "cannot specialize on trait `Clone`"

#![cfg_attr(nightly_probe, feature(min_specialization))]

use std::sync::Arc;

pub enum Shared<T> {
    Cloned(T),
    Handle(Arc<T>),
}

pub trait Share: Sized {
    fn share(stored: &Arc<Self>) -> Shared<Self>;
}

impl<T> Share for T {
    default fn share(stored: &Arc<T>) -> Shared<T> {
        Shared::Handle(Arc::clone(stored))
    }
}

impl<T: Clone> Share for T {
    fn share(stored: &Arc<T>) -> Shared<T> {
        Shared::Cloned(T::clone(stored))
    }
}
