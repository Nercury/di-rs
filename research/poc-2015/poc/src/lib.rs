//! Research build: the 2015 proof of concept from GitHub issue #1 of the `di` crate, checked on
//! Rust 1.100, together with the claim that its core design needs no `unsafe`, also when it is made
//! thread-safe.
//!
//! The PoC: `Dependencies` maps a parent `TypeId` to boxed constructors; `create_dependencies(p)`
//! runs every constructor registered for `P` and returns `Scope<P>`, which owns `p` and the
//! type-erased children (`Box<dyn Any>`), so children live exactly as long as their parent.
//!
//! # Modules
//!
//! - [`original`]: the PoC ported to edition 2024; the only edits are 12 `dyn` keywords.
//! - [`send`]: thread-safe variant, the PoC plus marker bounds (`dyn Fn(..) + Send + Sync`
//!   constructors, `Box<dyn Any + Send>` children).
//! - [`sync_via_mutex`], [`sync_via_wrapper`]: two ways to make a scope `Sync` while its children
//!   stay `Send`-only (children behind `std::sync::Mutex` or `sync_wrapper::SyncWrapper`).
//! - [`revised`]: the PoC with `&mut P` parent access and reverse-construction drop order.
//! - `assertions` (private): static assertions for checks 2 to 4, proven by every build.
//! - [`static_assert`]: `assert_send`, `assert_sync`, `assert_not_impl!`.
//! - [`harness`]: PASS/FAIL reporting and the runner for must-not-compile checks.
//!
//! The whole package (library and check binaries) is compiled with `unsafe_code = "forbid"` (see
//! `Cargo.toml`). The only `unsafe` in the workspace is the counting allocator of check 5, in the
//! separate `alloc-baseline` package; the one dependency, `sync_wrapper`, has one `unsafe impl Sync`
//! (see [`sync_via_wrapper`]).
//!
//! # Checks
//!
//! Run from the workspace root (`research/poc-2015`). Each command prints one `PASS`, `FAIL` or
//! `RESULT` line per check and exits with status 1 if any check failed.
//!
//! 1. `cargo +stable run -p poc2015 --bin check1-port`: the port compiles on stable under
//!    `forbid(unsafe_code)`, runs, and prints the same lines as the verbatim 2015 code, which is
//!    compiled in edition 2015 (compiles with deprecation warnings) and edition 2024 (E0782).
//! 2. `cargo +stable run -p poc2015 --bin check2-not-send-sync`: the PoC's `Dependencies` and
//!    `Scope<T>` are neither `Send` nor `Sync` (compile checks, with the compiler errors).
//! 3. `cargo +stable run -p poc2015 --bin check3-thread-safe`: the [`send`] variant is
//!    `Send + Sync`, `Scope<T>` is `Send` exactly when `T` is, one `Arc<Dependencies>` serves 8
//!    threads; compile checks for `Scope<Rc<..>>` and for what the marker bounds cost.
//! 4. `cargo +stable run -p poc2015 --bin check4-sync-scope`: `Scope<T>: Sync` with `Send`-only
//!    children via `Mutex`, `SyncWrapper`, and `std::sync::SyncView` (compile check: rejected by
//!    stable 1.100, accepted by `rustc +nightly`), plus sizes; also sharing only `&scope.obj`.
//! 5. `cargo +stable run --release -p alloc-baseline`: heap allocations per create for no
//!    constructors, 1 child, 3 children and a 2-level chain, `size_of` of scopes and registries
//!    (the binary's crate docs describe the method).
//! 6. `cargo +stable run -p poc2015 --bin check6-limitations`: drop order, `&P` vs `&mut P`,
//!    dependencies other than the parent, borrowing children and parents, unbounded recursion on
//!    registration cycles.
//!
//! All checks in sequence (bash):
//! `for b in check1-port check2-not-send-sync check3-thread-safe check4-sync-scope check6-limitations; do cargo +stable run -q -p poc2015 --bin $b || break; done && cargo +stable run -q --release -p alloc-baseline`
//!
//! # Compile checks
//!
//! Must-not-compile cases are single-file crates in `compile-checks/` that pull in the modules
//! under test with `#[path]`. The [`harness`] compiles each with plain `rustc` twice: the form that
//! must be rejected, and a control that differs by `--cfg control`, the edition, or the toolchain
//! and must compile. A case passes only if the rejection contains the expected texts and the
//! control compiles; the full compiler output is printed with toolchain and output paths shown as
//! `$SYSROOT` and `$OUT`. Plain `rustc` resolves through rustup to the toolchain of the
//! `cargo +stable` that started the check. Outputs go to `target/<profile>/compile-checks/`.
//! Doctests were not used for this: on stable, rustdoc ignores the error code in
//! `compile_fail,E0277`, so any compile error would pass.

#[macro_use]
pub mod static_assert;

pub mod harness;
pub mod original;
pub mod revised;
pub mod send;
pub mod sync_via_mutex;
pub mod sync_via_wrapper;

mod assertions;
