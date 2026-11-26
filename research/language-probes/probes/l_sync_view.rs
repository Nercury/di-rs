//! `std::sync::Exclusive` was renamed `std::sync::SyncView` (gate `exclusive_wrapper`). It makes
//! a `Send + !Sync` value (a receiver, a future) `Sync` by only granting `&mut` access, so a
//! `Sync` container can own it without a `Mutex`. Unstable on 1.100; the nightly library marks it
//! stable since 1.101.0, so nightly needs no gate.
//@ type: lib
//@ stable: error[E0658] "use of unstable library feature `exclusive_wrapper`"
//@ nightly: ok
//@ nightly+gate: ok "the feature `exclusive_wrapper` has been stable since 1.101.0"

#![cfg_attr(nightly_probe, feature(exclusive_wrapper))]

use std::sync::SyncView;
use std::sync::mpsc::Receiver;

pub struct Inbox {
    pub name: &'static str,
    pub receiver: SyncView<Receiver<u32>>,
}

impl Inbox {
    pub fn recv(&mut self) -> Option<u32> {
        self.receiver.as_mut().recv().ok()
    }
}

fn require_sync<T: Sync>() {}

pub fn inbox_is_sync() {
    require_sync::<Inbox>();
}
