//! Research build: verifies suspected defects of the legacy `di` crate (v0.2.0, Rust 2015
//! edition), used unchanged through `di = { path = "di-0.2" }`. That directory holds a copy of
//! the crate's `Cargo.toml` and `src` as they were at the repository root, taken before the root
//! crate was replaced. Where the checks cite `di/src/<file>:<line>`, the file is
//! `di-0.2/src/<file>`, which is also how the reported panics name it.
//!
//! The runtime checks live in [`checks`] and run through the `defects` binary, which prints one
//! `RESULT check<N>.<case>: ...` line per case on stdout. Panics raised inside `di` are caught
//! by [`harness::catch`] and echoed on stderr as `[panic] thread '<name>' at <file:line>: <msg>`,
//! so each reported panic names the `di` source line that raised it. Cases that can deadlock run
//! on a watchdog thread with a 2 second timeout ([`harness::run_with_timeout`]). Programs that
//! must not compile are `compile_fail` doctests with error codes in [`must_not_compile`]; with
//! `--nocapture` rustdoc prints each one's compiler error. The same module holds two `no_run`
//! doctests: data races through `Scope` that compile (they are never executed).
//!
//! What each check demonstrates:
//!
//! 1. `Scope<T>` is `Send + Sync` for every `T` (`Rc`, `RefCell`), and an `Rc` (as the scope's
//!    object, or as a child of a `Send + Sync` parent) can be dropped on another thread while a
//!    clone stays behind. `Deps` is `Send + Sync`, but its API cannot store non-thread-safe state.
//! 2. `bridge` registered twice for one pair: the second closure never runs, the first runs k*k
//!    times; with different child types, values of one type are processed as the other.
//! 3. The bridge child is owned by the scope created second and outlives the first parent; unit
//!    bridges leave side effects on a parent after the other parent is gone.
//! 4. Holding a bridged instance's lock (directly, through `when_ready`, or across two threads)
//!    while a partner is created deadlocks.
//! 5. Reachable `expect` panics: poisoned instance or inceptor mutexes, panics in `Drop`, and a
//!    process abort; `explode`'s "expected arc to be last remaining" is attacked but not reached.
//! 6. Self-bridge deadlock, zombie instances after a failed `create`, inconsistent drop order,
//!    bridges that ignore earlier instances, and contention on the per-pair inceptor mutex.
//!
//! Commands, run from this directory. `.cargo/config.toml` sets `build.warnings = "allow"`
//! because cargo replays the `di` crate's 63 cached edition-2015 warnings on every run; add
//! `--config 'build.warnings="warn"'` to see them.
//!
//! | Check | Command |
//! |---|---|
//! | all runtime checks | `cargo +stable run -q --bin defects` |
//! | 1 static assertions, `Rc` dropped on another thread | `cargo +stable run -q --bin defects -- check1` |
//! | 1 `Deps` state, controls, racing programs that compile; 6 `di::Result` not `Send` | `cargo +stable test --doc -- --nocapture --test-threads=1` |
//! | 1 Miri data-race run | `cargo +nightly miri --version` (Miri is not installed here) |
//! | 2 one pair registered twice | `cargo +stable run -q --bin defects -- check2` |
//! | 3 bridge child owner and lifetime | `cargo +stable run -q --bin defects -- check3` |
//! | 4 re-entrancy deadlocks | `cargo +stable run -q --bin defects -- check4` |
//! | 5 reachable panics, abort | `cargo +stable run -q --bin defects -- check5` |
//! | 6 further defects | `cargo +stable run -q --bin defects -- check6` |
//! | the `di` crate's own tests | `cargo +stable test -p di` |

pub mod checks;
pub mod harness;
pub mod model;
pub mod must_not_compile;
