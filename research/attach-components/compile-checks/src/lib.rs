//! Must-not-compile fixtures for `di`, one module each.
//!
//! Every fixture has two forms that differ in one line or in the position of one line. Without
//! features the crate holds the control forms and compiles. A feature named after a fixture
//! switches that fixture to the form the compiler must reject. The binary of this package runs
//! both builds for every fixture; see `main.rs`.

#![forbid(unsafe_code)]
#![allow(dead_code)]

mod borrowed_parent;
mod component_outlives_scope;
mod emit_while_borrowed;
mod foreign_emit;
mod scope_is_not_send;
