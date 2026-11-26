//! The PhantomData markers from f_phantom_markers are enforced: requiring `Send` of a type with
//! a `PhantomData<*const ()>` field, or `Sync` of one with `PhantomData<Cell<()>>`, fails with
//! E0277 naming the marker type. Must not compile.
//@ type: lib
//@ stable: error[E0277] "`*const ()` cannot be sent between threads safely" "`Cell<()>` cannot be shared between threads safely"
//@ nightly: error[E0277] "`*const ()` cannot be sent between threads safely" "`Cell<()>` cannot be shared between threads safely"

use std::cell::Cell;
use std::marker::PhantomData;

pub struct UiHandle {
    pub id: u32,
    _not_send: PhantomData<*const ()>,
}

pub struct LocalCache {
    _not_sync: PhantomData<Cell<()>>,
}

fn assert_send<T: Send>() {}
fn assert_sync<T: Sync>() {}

pub fn rejected() {
    assert_send::<UiHandle>();
    assert_sync::<LocalCache>();
}
