//! `core::error::Error` is usable in `#![no_std]` crates on stable (since 1.81), so a DI core
//! can define error types (e.g. "missing dependency") without depending on `std`.
//@ type: lib
//@ stable: ok
//@ nightly: ok

#![no_std]

use core::error::Error;
use core::fmt;

#[derive(Debug)]
pub struct MissingDependency {
    pub type_name: &'static str,
}

impl fmt::Display for MissingDependency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "missing dependency: {}", self.type_name)
    }
}

impl Error for MissingDependency {}

pub fn as_dyn_error(error: &MissingDependency) -> &(dyn Error + 'static) {
    error
}
