//! Stable replacement for negative impls of `Send`/`Sync`: zero-sized `PhantomData` marker fields.
//! `PhantomData<*const ()>` removes both, `PhantomData<MutexGuard<'static, ()>>` removes only
//! `Send`, and `PhantomData<Cell<()>>` removes only `Sync`. All markers are zero-sized. Only the
//! existing auto traits can be controlled this way; new auto traits are nightly-only.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::cell::Cell;
use std::marker::PhantomData;
use std::mem::size_of;
use std::sync::MutexGuard;

struct NotSendNotSync(PhantomData<*const ()>);
struct NotSendButSync(PhantomData<MutexGuard<'static, ()>>);
struct SendButNotSync(PhantomData<Cell<()>>);

struct UiHandle {
    id: u32,
    _not_send: NotSendButSync,
}

fn assert_sync<T: Sync>() {}
fn assert_send<T: Send>() {}

fn main() {
    assert_sync::<NotSendButSync>();
    assert_send::<SendButNotSync>();
    assert_sync::<UiHandle>();
    let sizes = [size_of::<NotSendNotSync>(), size_of::<NotSendButSync>(), size_of::<SendButNotSync>()];
    assert_eq!(sizes, [0, 0, 0]);
    assert_eq!(size_of::<UiHandle>(), size_of::<u32>());
    println!("RESULT marker sizes (not Send+Sync, not Send, not Sync) = {sizes:?}; UiHandle = {} bytes", size_of::<UiHandle>());
}
