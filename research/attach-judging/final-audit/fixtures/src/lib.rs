//! Must-not-compile fixtures of the final audit, one module each: what the hook mechanism of the
//! build in research/attach must keep impossible, beyond the fixtures the build brings itself
//! (research/attach/fixtures: the lock, a hook for the wrong parent, inference, shared against
//! exclusive).
//!
//! Every fixture has a control form, which compiles, and a rejected form behind the cargo
//! feature named after the module. `../run-probes.sh` checks the crate without features and
//! once per feature, and keeps the compiler's words in `target/logs/fixture-<name>.txt`.
//!
//! - `attached_kept_across_attach`: the handle of a mod cannot be used after the next `attach`.
//!   That is what keeps the hooks of an event in the order of their children, which the dispatch
//!   relies on.
//! - `emit_in_constructor`: a constructor gets `&mut P`, not the scope: it cannot emit on the
//!   scope that is being built.
//! - `hook_keeps_cx`, `constructor_keeps_cx`: a `Cx` cannot be kept in a child.
//! - `hook_keeps_args`: what the arguments of an event lend cannot be kept in a child.
//! - `scope_by_hand`: a `Scope` cannot be made without a registry.
//! - `registry_to_thread`: in step 1 a locked registry cannot be shared with another thread.

#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports, unused_variables)]

mod attached_kept_across_attach;
mod constructor_keeps_cx;
mod emit_in_constructor;
mod hook_keeps_args;
mod hook_keeps_cx;
mod registry_to_thread;
mod scope_by_hand;
