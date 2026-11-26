//! Fallible lazy initialization (`OnceLock::get_or_try_init`, the natural primitive for a
//! fallible singleton constructor) is still unstable (`once_cell_try`) on both toolchains.
//@ type: lib
//@ stable: error[E0658] "use of unstable library feature `once_cell_try`"
//@ nightly: error[E0658] "use of unstable library feature `once_cell_try`"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(once_cell_try))]

use std::sync::OnceLock;

pub fn database(cell: &OnceLock<String>) -> Result<&String, std::io::Error> {
    cell.get_or_try_init(|| Ok(String::from("postgres://db")))
}
