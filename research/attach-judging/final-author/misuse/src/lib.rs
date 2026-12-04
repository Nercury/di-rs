//! judge probe: the mistakes of a mod author, a core author and an app author that the compiler
//! stops. One module each, in two forms that differ in one statement: the control form compiles,
//! the feature named after the module switches to the mistake. `run.sh` checks the crate without
//! features and once per feature and keeps the compiler output.
//!
//! By hand, from this workspace: `cargo +stable check -p misuse --features no_parent_type`.
//!
//! The mistakes that compile are the binaries in `src/bin`.
#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports, unused_variables, unused_mut)]

mod bare_parent_behaviour;
mod constructor_moves_capture;
mod display_for_scope;
mod event_not_named;
mod foreign_emit_of_mod_event;
mod forgot_cx_argument;
mod forgot_cx_create_emits;
mod hook_keeps_own_state;
mod hook_wrong_arity;
mod late_registration;
mod no_parent_type;
mod no_trait_import;
mod parent_by_value;
mod shared_hook_plain_state;
mod shared_hook_wants_mut_scope;
mod sibling_in_hook;
mod wrong_event_kind;
mod wrong_parent_event;
