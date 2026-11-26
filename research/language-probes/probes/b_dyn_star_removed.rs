//! `dyn*` (the pointer-sized trait object that the original async-fn-in-dyn-trait experiment
//! returned from dyn calls) no longer parses on nightly, and its gate reports "feature has been
//! removed ... as it was no longer necessary for AFIDT". Together with b_dyn_async_fn_trait this
//! shows there is currently no working nightly path to `dyn Trait` with `async fn`.
//@ type: lib
//@ stable: error "expected `mut` or `const` keyword in raw pointer type"
//@ nightly: error "expected `mut` or `const` keyword in raw pointer type"
//@ nightly+gate: error[E0557] "removed as it was no longer necessary for AFIDT (async fn in dyn trait) support"

#![cfg_attr(nightly_probe, feature(dyn_star))]

use std::fmt::Debug;

pub fn erase(value: usize) -> dyn* Debug {
    value as dyn* Debug
}
