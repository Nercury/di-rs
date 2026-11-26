//! The old name `std::sync::Exclusive` no longer resolves on either toolchain (it survives only
//! as a doc alias of `SyncView`), so code written against the original API must be updated.
//@ type: lib
//@ stable: error[E0432] "no `Exclusive` in `sync`"
//@ nightly: error[E0432] "no `Exclusive` in `sync`"
//@ nightly+gate: error[E0432] "no `Exclusive` in `sync`"

#![cfg_attr(nightly_probe, feature(exclusive_wrapper))]

use std::sync::Exclusive;

pub struct Holder {
    pub value: Exclusive<u32>,
}
