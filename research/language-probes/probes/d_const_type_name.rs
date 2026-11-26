//! `std::any::type_name` is not callable in const context on stable (`const_type_name`), so
//! readable compile-time names for keys (e.g. in const panics about missing registrations) need
//! nightly.
//@ type: lib
//@ stable: error "`std::any::type_name` is not yet stable as a const fn"
//@ nightly: error "`std::any::type_name` is not yet stable as a const fn"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(const_type_name))]

pub const NAME: &str = std::any::type_name::<Vec<u32>>();
