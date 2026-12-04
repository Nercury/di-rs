//! Compile-time probes of two fixes in research/attach/di: the worded error for the wrong kind
//! of event (`#[diagnostic::on_unimplemented]` on `Event` and `EventMut`) and `#[must_use]` on
//! `Scope`. Every function has a control form, which compiles without features, and a form
//! under test behind a feature. `probes.sh` runs them.

#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports)]

mod kinds;
mod must_use;
