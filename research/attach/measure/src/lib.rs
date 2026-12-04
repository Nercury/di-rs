//! Measurement support for the `attach` research build: a counting global allocator,
//! a timing loop, and a way to run a measurement in a process pinned to a fast core. The
//! binaries of this package print the results:
//!
//! - `measure`: the editor scenario (variants m0 to m4 and the hand-written floor, the size of
//!   the handle, registration, one resize plus one rendering, emits and a lookup).
//! - `variants`: the mechanisms that were compared before `di` took its shape (how a scope keeps
//!   and drops its children, where the hooks are kept, how a hook finds its child).
//! - `layouts`: builds `measure` several times so that its code lands at different addresses,
//!   and prints the range of every result.
//!
//! A fourth program is a workspace of its own next to this package, `research/attach/versus`,
//! because it needs a sibling directory: this build and `attach-components` in one process, for
//! what can only be said about the two when both are measured under the same conditions.
//!
//! `cargo +stable build --release -p measure` builds all three into `target\release`. Start
//! `measure.exe` and `variants.exe` from there: that is the way to get timings that can be
//! trusted on the machine this was written on, see [`launch`]. `cargo +stable run --release -p
//! measure` prints the same lines, with a note that it was started through cargo.
//!
//! What a timing of this package can be trusted for: the same executable repeats a result within
//! one or two percent, and a result that was taken while the machine was busy is marked
//! `UNRELIABLE`. A difference of a few nanoseconds between two builds is not evidence of
//! anything until it is larger than what the placement of code and data alone does, and until
//! it shows in more than one build of the program that measures it: [`timing`] has what was
//! seen within a process and between builds, and the docs of the `layouts` binary what was seen
//! between executables of one source.
//!
//! This package holds the only `unsafe` code of the build: the `GlobalAlloc` implementation in
//! [`alloc`], which forwards to the system allocator and counts.
//!
//! The library depends on nothing. The binaries `measure` and `variants` depend on `di` and the
//! scenario crates through the default feature `harness`, so `app` can use the allocator
//! without them.

#![deny(unsafe_code)]

pub mod alloc;
pub mod launch;
pub mod timing;
