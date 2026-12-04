//! Step 1 is single-threaded. A scope cannot move to another thread whatever its parent type
//! is, because its children are stored without a `Send` bound. A registry cannot be shared
//! between threads, because its constructors and hooks are stored without bounds. `di` has no
//! `unsafe impl`. Control: the parent type alone is `Send` and `Sync`. Rejected: a scope of it
//! is `Send`, and the registry is `Sync`.

fn assert_send<T: Send>() {}
fn assert_sync<T: Sync>() {}

#[cfg(not(feature = "scope_is_not_send"))]
pub fn probes() {
    assert_send::<String>();
    assert_sync::<String>();
}

#[cfg(feature = "scope_is_not_send")]
pub fn probes() {
    assert_send::<di::Scope<String>>();
    assert_sync::<di::Registry>();
}
