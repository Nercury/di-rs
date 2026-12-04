//! Must-not-compile fixtures of the crate audit, one module each: what the two decisions made
//! of the crate must keep impossible, and what the compiler says when it is tried.
//!
//! Every fixture has a control form, which compiles, and a rejected form behind the cargo
//! feature named after the module. `../fixtures.sh` checks the crate without features and once
//! per feature, and keeps the words of the compiler in `target/logs/fixtures/<name>.txt`.
//!
//! Decision 1, what a registry stores is `Send + Sync`:
//! - `captures_rc_attach`, `captures_rc_attached_on`, `captures_rc_attached_on_mut`,
//!   `captures_rc_builder_on`, `captures_rc_builder_on_mut`: each of the five calls that
//!   register a closure rejects one that captures an `Rc`.
//! - `captures_cell`: `Send` alone is not enough.
//! - `captures_rc_sink`: the test sink of the research scenario, as a mod author would meet it.
//!
//! Decision 1, a scope stays on its thread:
//! - `scope_moved_to_thread`, `scope_shared_with_scoped_thread`, `scope_sent_through_channel`,
//!   `scope_in_mutex_to_thread`, `scope_in_static`, `children_sent_to_scoped_thread`.
//!
//! Decision 2, a scope has no methods:
//! - `old_call_forms`: what the compiler says to the method forms of research/attach.
//! - `scope_trait_method_hides`, `parent_method_by_value`: the two limits of "a method call
//!   reaches the parent": a trait the scope implements, and a method that takes the parent by
//!   value. Both hold for `Rc` as well.
//!
//! The crate docs:
//! - `must_use_statement`: where the compiler warns about a scope that is dropped on the spot.
//! - `registry_registers`: the lock.

#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports, unused_variables)]

mod captures_cell;
mod captures_rc_attach;
mod captures_rc_attached_on;
mod captures_rc_attached_on_mut;
mod captures_rc_builder_on;
mod captures_rc_builder_on_mut;
mod captures_rc_sink;
mod children_sent_to_scoped_thread;
mod must_use_statement;
mod old_call_forms;
mod parent_method_by_value;
mod registry_registers;
mod scope_in_mutex_to_thread;
mod scope_in_static;
mod scope_moved_to_thread;
mod scope_sent_through_channel;
mod scope_shared_with_scoped_thread;
mod scope_trait_method_hides;
