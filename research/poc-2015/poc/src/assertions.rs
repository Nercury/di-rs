//! Static assertions for checks 2, 3 and 4. They are evaluated whenever this crate compiles, so every
//! successful build of it is the proof. The compile-check fixtures show the matching compiler errors.
//!
//! Positive claims over all `T` are generic functions: they type-check once for every `T` that
//! satisfies the bounds. Negative claims are `assert_not_impl!` on representative types, since stable
//! Rust has no negative bounds.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use crate::static_assert::{assert_send, assert_sync};
use crate::{original, send, sync_via_mutex::MutexScope, sync_via_wrapper::WrapperScope};

// Check 2: the PoC's registry and scope are neither `Send` nor `Sync`.
assert_not_impl!(original::Dependencies: Send);
assert_not_impl!(original::Dependencies: Sync);
assert_not_impl!(original::Scope<i32>: Send);
assert_not_impl!(original::Scope<i32>: Sync);

// Check 3: with marker bounds the registry is `Send + Sync` ...
const _: () = {
    assert_send::<send::Dependencies>();
    assert_sync::<send::Dependencies>();
    assert_send::<Arc<send::Dependencies>>();
    assert_sync::<Arc<send::Dependencies>>();
};

// ... `Scope<T>` is `Send` for every `T: Send` ...
const fn _scope_is_send_when_t_is_send<T: Send>() {
    assert_send::<send::Scope<T>>();
}

// ... and not `Send` when `T` is not (the auto impl is `Scope<T>: Send` iff `T: Send`, because the
// children field is `Send` for every `T`).
assert_not_impl!(send::Scope<Rc<i32>>: Send);
assert_not_impl!(send::Scope<*const u8>: Send);
assert_not_impl!(send::Scope<Box<dyn Any>>: Send);

// `Box<dyn Any + Send>` children are not `Sync`, so no `send::Scope<T>` is `Sync`. Check 4 is about this.
assert_not_impl!(send::Scope<i32>: Sync);

// Check 4: with children behind a `Mutex` or `SyncWrapper`, `Scope<T>` is `Sync` exactly when
// `T: Sync` (and still `Send` exactly when `T: Send`), while children stay `Send`-only.
const fn _mutex_scope_is_sync_when_t_is_sync<T: Sync>() {
    assert_sync::<MutexScope<T>>();
}
const fn _mutex_scope_is_send_when_t_is_send<T: Send>() {
    assert_send::<MutexScope<T>>();
}
assert_not_impl!(MutexScope<Cell<i32>>: Sync);
assert_not_impl!(MutexScope<Rc<i32>>: Send);

const fn _wrapper_scope_is_sync_when_t_is_sync<T: Sync>() {
    assert_sync::<WrapperScope<T>>();
}
const fn _wrapper_scope_is_send_when_t_is_send<T: Send>() {
    assert_send::<WrapperScope<T>>();
}
assert_not_impl!(WrapperScope<Cell<i32>>: Sync);
assert_not_impl!(WrapperScope<Rc<i32>>: Send);
