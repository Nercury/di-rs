//! Must-not-compile fixtures for `di`, one module each.
//!
//! Every fixture has two forms that differ in one line or one statement. Without features this
//! crate holds the control forms and compiles. The feature named after a fixture switches that
//! fixture to the form the compiler must reject. `tests/must_not_compile.rs` of the `di` package
//! checks this crate once without features and once per feature, and looks for what each
//! rejection has to say. Requiring the control to compile keeps an unrelated mistake in a
//! fixture from passing as the expected rejection.
//!
//! Fixtures that need events which another crate defines use `editor-core`, the base crate in
//! the directory `core`.

#![forbid(unsafe_code)]
// The two forms of a fixture use different items and imports, and a control form keeps the
// statements of the rejected form even where they could be shorter.
#![allow(dead_code, unused_imports, clippy::let_and_return)]

mod add_non_plugin;
mod add_registration_function;
mod async_closure_captures_rc;
mod async_closure_to_attach;
mod attach_async_returns_result;
mod attach_returns_boxed_future;
mod attach_returns_future;
mod attach_returns_result;
mod borrowed_parent;
mod builder_after_lock;
mod child_borrows_parent;
mod child_outlives_children;
mod constructor_captures_rc;
mod create_async_send;
mod exclusive_lends_scope;
mod exclusive_through_shared;
mod foreign_emit;
mod hook_captures_rc;
mod hook_in_variable;
mod missing_parent_annotation;
mod plugin_register_by_reference;
mod question_mark_in_attach;
mod register_after_lock;
mod require_non_plugin;
mod scope_is_not_send;
mod scope_sent_to_thread;
mod shared_hook_mutates;
mod shared_hook_state;
mod stray_semicolon;
mod try_attach_string_error;
mod unwind_needs_assert;
mod wrong_event_kind;
mod wrong_event_kind_emit;
mod wrong_parent_emit;
mod wrong_parent_hook;
