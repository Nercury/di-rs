//! Research build: composing independent feature crates into one axum 0.8.9 app, and where
//! that diverges from registering a Symfony bundle. Requests run in-process through
//! `tower::ServiceExt::oneshot`; nothing binds a port.
//!
//! # Workspace
//!
//! - `crates/db`: shared infrastructure, a pool with an async, fallible `connect`.
//! - `crates/users`, `crates/audit`: feature crates, each with its own state type and routes,
//!   offered in four wiring styles (`fromref`, `with_state`, `extension`, `bundle`). `users`
//!   also carries the users->audit bridge points: Cargo feature `audit` (approach A) and the
//!   `UserEvents` hooks (approaches C and D).
//! - `crates/users-audit`: bridge crate, the only crate that knows both features (C, D).
//! - `crates/users-optional-audit`: users written with `Option<AuditLog>` state (approach B).
//! - `app`: compositions ([`compose`], [`bridge`], [`boot`]), check runners ([`checks`]), one
//!   binary per check, and the tests.
//! - `probes`: a separate workspace for builds that are expected to fail (Cargo feature
//!   unification, two versions of one crate), driven by `app/tests/probes.rs`.
//!
//! # Commands (run in `research/axum-composition`)
//!
//! - Check 1: `cargo +stable run -p app --bin check1_composition`
//! - Check 2: `cargo +stable run -p app --bin check2_failure_modes`
//! - Check 3: `cargo +stable run -p app --bin check3_self_contained`
//! - Check 4: `cargo +stable run -p app --bin check4_bridge`
//! - Check 5: `cargo +stable run -p app --bin check5_async_construction`
//! - Compiler errors used by checks 2 to 5, verified against the snapshots in
//!   `app/tests/ui/*.stderr`: `cargo +stable test -p app --test compile_fail`
//! - Feature unification and crate version split (checks 3 and 4; one step runs
//!   `cargo +nightly`): `cargo +stable test -p app --test probes -- --nocapture`
//! - All of the above as assertions: `cargo +stable test --workspace`
//!
//! Every check prints one `PASS`/`FAIL`/`RESULT` line per item; binaries exit non-zero on a
//! `FAIL`.
//!
//! # What the checks demonstrate
//!
//! 1. Composition options ([`compose`]). Glue lines the app writes per feature, counted from
//!    the source: derived `FromRef` app state 3, hand-written `FromRef` 8, per-feature
//!    `with_state` 2, `Extension` layers 3, self-contained `fn router(pool) -> Router` 1 (plus
//!    one Cargo.toml line per feature in every style). Per request, axum clones the whole app
//!    state twice, so with a derived app state every feature's substate is cloned on every
//!    request (`AuditState` twice for a `GET /users`); an `Arc` app state with hand-written
//!    impls avoids that at 8 glue lines per feature. `Extension` clones each layer's value per
//!    request and re-layers every route per connection (14 clones per feature here).
//! 2. Failure modes ([`checks::check2`]). Missing state is a compile error, but its text
//!    depends on inference: when the missing substate type has no `FromRef` impl besides
//!    axum's blanket `impl<T: Clone> FromRef<T> for T`, rustc infers the router's state to be
//!    that substate and reports a mismatch at `with_state` plus a bound on a substate that is
//!    present (`UsersState: FromRef<audit::AuditLog>` when the audit log is missing). One more
//!    `FromRef` impl for that type anywhere in the graph yields the direct message instead,
//!    as does naming the state on the feature call (`routes::<AppState>()`); annotating the
//!    router (`Router::<AppState>::new()`) does not, because `merge` is generic over its
//!    argument (`R: Into<Router<S>>`). A missing `Extension` compiles and returns `500`
//!    "Missing request extension: ..." only when that route is hit; `layer` before `merge`
//!    misses the routes merged after it.
//! 3. Self-contained features ([`checks::check3`]). Routes + state + middleware ship without
//!    the app naming internal types, and feature middleware stays with its routes. Sharing
//!    breaks the encapsulation: a feature that opens its own pool duplicates it, a shared pool
//!    or service must be built by the app and passed in (users->audit wiring: 5 glue lines
//!    instead of 2), two values of one type cannot sit in one `FromRef` state, two versions of
//!    the pool crate cannot share a pool, and equal paths or an app "override" panic at
//!    startup.
//! 4. Bridge approaches ([`bridge`]). A: Cargo feature, static and compile-time required, but
//!    decided per cargo invocation (feature unification flips or breaks other apps; only
//!    nightly `-Zfeature-unification` opts out). B: `Option<AuditLog>` via `FromRef`, needs a
//!    hard dependency on audit. C: `Arc<dyn UserEvents>`, no coupling, 16-byte handle, an async
//!    hook needs a boxed future (one extra allocation per call). D: generic hook, static and
//!    decoupled, but the app must name the type and needs one router per variant.
//! 5. Construction ([`boot`]). Router building is synchronous; async and fallible
//!    constructors run first, in an order and concurrency the app writes by hand, with an app
//!    error type unifying the features' errors. A failure aborts startup unless the app opts
//!    into degrading; lazy state moves the failure to a `500` on every request.

pub mod alloc_count;
pub mod boot;
pub mod bridge;
pub mod checks;
pub mod compose;
pub mod glue;
pub mod http;
pub mod panics;
pub mod report;
pub mod snapshots;

/// Single-threaded runtime: requests go through `oneshot`, nothing listens on a socket.
pub fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
}

/// Runtime with a paused clock: sleeps complete instantly and advance virtual time, so
/// startup durations in check 5 are exact.
pub fn paused_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .expect("tokio runtime")
}
