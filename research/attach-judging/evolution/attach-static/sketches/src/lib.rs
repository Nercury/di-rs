//! Sketches of the axes that step 1 leaves out, kept apart from the step-1 crates. Each file in
//! `tests/` is one sketch and says what it shows and what it leaves open.
//!
//! Run: `cargo +stable test -p sketches`.
//!
//! - `tests/borrowed.rs`: parents, mods and children that borrow (no `'static` bound exists).
//! - `tests/threads.rs`: `Send`/`Sync` of registries and scopes, with no change to `di`.
//! - `tests/replace.rs`: an app replaces or drops one mod of a crate's registration.
//! - `tests/constructors.rs`: fallible and async constructors as traits next to `di::Mod`.
//! - `tests/dynamic.rs`: a set of mods known only at run time, hosted by one static mod.
//! - `tests/join.rs`: a child of two parents that ride along with the same owner.

#![forbid(unsafe_code)]
