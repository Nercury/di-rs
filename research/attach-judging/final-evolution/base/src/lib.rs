//! Evolution probes on the UNCHANGED `di` of research/attach. Nothing here patches the library:
//! what works in this crate works on step 1 as built.
//!
//! - [`join`]: several parents, route 1 of the plan: two ordinary mods, a weak index of live
//!   instances and a cell per product.
//! - `tests/join.rs`, `tests/space_join.rs`: both routes to several parents, and whether a join
//!   product can take part in the behaviour of both parents now that hooks live in the registry.
//! - `tests/hooks_and_errors.rs`: what a hook can do about failure without any change to `di`.
//! - `tests/corners.rs`: properties of the design that later steps run into.

#![forbid(unsafe_code)]

pub mod join;
