//! Must-not-compile fixtures of the evolution probes, one module each.
//!
//! Every fixture has two forms that differ in one line or one statement. Without features the
//! crate holds the control forms and compiles. The feature named after a fixture switches that
//! fixture to the form the compiler must reject. Requiring the control to compile keeps an
//! unrelated mistake in a fixture from passing as the expected rejection.

#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports, unused_variables, clippy::let_and_return)]

mod fallible;
mod islands;
mod modes;
mod registrar;
mod sendable;
mod step1;
