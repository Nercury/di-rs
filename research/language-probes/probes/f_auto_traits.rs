//! User-defined auto traits (`auto trait Pluggable {}`) plus negative impls would let a DI
//! library define a marker that every type has unless it structurally contains an opted-out
//! type, as `Send` works. Nightly only (`auto_traits`, `negative_impls`).
//@ type: lib
//@ stable: error[E0658] "auto traits are experimental and possibly buggy" "negative impls are experimental"
//@ nightly: error[E0658] "auto traits are experimental and possibly buggy" "negative impls are experimental"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(auto_traits, negative_impls))]

pub auto trait Pluggable {}

pub struct RawHandle;

impl !Pluggable for RawHandle {}

pub struct Config {
    pub name: String,
}

fn require_pluggable<T: Pluggable>() {}

pub fn plain_types_are_pluggable() {
    require_pluggable::<Config>();
    require_pluggable::<Vec<Config>>();
}
