//! Must-not-compile fixtures for `di`, one module each.
//!
//! Every fixture has two forms that differ in one line or one statement. Without features the
//! crate holds the control forms and compiles. The feature named after a fixture switches that
//! fixture to the form the compiler must reject. `app` builds the crate once without features and
//! once per feature, compares the error codes and prints the compiler output (checks c3, r3 to r6
//! and x1). Requiring the control to compile keeps an unrelated mistake in a fixture from passing
//! as the expected rejection.
//!
//! By hand, from the workspace root: `cargo +stable check -p fixtures` compiles, and
//! `cargo +stable check -p fixtures --features wrong_parent_hook` shows one rejection. Building
//! the workspace with `--all-features` switches every fixture to its rejected form and fails, as
//! it should.

#![forbid(unsafe_code)]
// The two forms of a fixture use different items and imports, and a control form keeps the
// statements of the rejected form even where they could be shorter.
#![allow(dead_code, unused_imports, clippy::let_and_return)]

mod borrowed_parent;
mod builder_after_lock;
mod child_borrows_parent;
mod exclusive_through_shared;
mod foreign_emit;
mod hook_in_variable;
mod missing_parent_annotation;
mod register_after_lock;
mod scope_is_not_send;
mod shared_hook_mutates;
mod shared_hook_state;
mod stray_semicolon;
mod wrong_event_kind;
mod wrong_parent_emit;
mod wrong_parent_hook;
