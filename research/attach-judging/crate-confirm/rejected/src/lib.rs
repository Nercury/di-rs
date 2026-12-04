//! Uses of `di` that the compiler rejects, one module each; see `Cargo.toml`.

#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports)]

mod clone_through_shared_ref;
mod clone_through_shared_ref_lint;
mod registry_under_catch_unwind;
