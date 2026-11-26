//! `Result::into_ok` (unwrap a `Result<T, !>` without a panic path) is unstable on 1.100
//! (`unwrap_infallible`); the nightly library marks it stable since 1.101.0.
//@ type: lib
//@ stable: error[E0658] "use of unstable library feature `unwrap_infallible`"
//@ nightly: ok
//@ nightly+gate: ok "the feature `unwrap_infallible` has been stable since 1.101.0"

#![cfg_attr(nightly_probe, feature(unwrap_infallible))]

use std::convert::Infallible;

fn infallible_ctor() -> Result<u32, Infallible> {
    Ok(1)
}

pub fn value() -> u32 {
    infallible_ctor().into_ok()
}
