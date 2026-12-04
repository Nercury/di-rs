//! Measurement support for the `attach-lean-erased` research build: a counting global allocator,
//! a timing loop, and a way to run a measurement in a process pinned to the fast cores. The
//! binaries of this package print the results:
//!
//! - `cargo +stable run --release -p measure`: the editor scenario (variants m0 to m4 and the
//!   hand-written floor).
//! - `cargo +stable run --release -p measure --bin variants`: the registry designs that were
//!   compared before `di` took its shape.
//!
//! Both print the same lines when their executables in `target\release` are run directly, which
//! is the way to get timings that can be trusted on the machine this was written on; see
//! [`launch`].
//!
//! This package holds the only `unsafe` code of the build: the `GlobalAlloc` implementation in
//! [`alloc`], which forwards to the system allocator and counts.
//!
//! The library depends on nothing. The binaries depend on `di` and the scenario crates through
//! the default feature `harness`, so `app` can use the allocator without them.

#![deny(unsafe_code)]

pub mod alloc;
pub mod launch;
pub mod timing;
