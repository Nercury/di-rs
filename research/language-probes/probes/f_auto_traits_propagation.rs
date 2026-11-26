//! The opt-out of a user-defined auto trait propagates structurally: a struct containing the
//! opted-out `RawHandle` is not `Pluggable` either, and the error names the field's type.
//! Must not compile, on nightly with the gates as well.
//@ type: lib
//@ stable: error[E0658] "auto traits are experimental and possibly buggy"
//@ nightly: error[E0658] "auto traits are experimental and possibly buggy"
//@ nightly+gate: error[E0277] "the trait bound `RawHandle: Pluggable` is not satisfied in `Service`"

#![cfg_attr(nightly_probe, feature(auto_traits, negative_impls))]

pub auto trait Pluggable {}

pub struct RawHandle;

impl !Pluggable for RawHandle {}

pub struct Service {
    pub handle: RawHandle,
}

fn require_pluggable<T: Pluggable>() {}

pub fn containing_type_is_not_pluggable() {
    require_pluggable::<Service>();
}
