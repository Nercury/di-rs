//! A scope keeps its children without bounds, so that a child can hold an `Rc`. That binds every
//! scope to the thread that created it: `Scope<P>` is neither `Send` nor `Sync` whatever `P` is,
//! and `di` has no `unsafe impl` that could say otherwise. What threads share is the registry
//! and its contexts. Control: for any parent type that is `Send + Sync`, that type, the
//! registry and a context are. Rejected: a scope of that parent type is.

fn assert_send<T: Send>() {}
fn assert_sync<T: Sync>() {}

#[cfg(not(feature = "scope_is_not_send"))]
pub fn probes<P: Send + Sync + 'static>() {
    assert_send::<P>();
    assert_sync::<P>();
    assert_send::<di::Registry>();
    assert_sync::<di::Registry>();
    assert_send::<di::Cx<'static>>();
    assert_sync::<di::Cx<'static>>();
}

#[cfg(feature = "scope_is_not_send")]
pub fn probes<P: Send + Sync + 'static>() {
    assert_send::<di::Scope<P>>();
    assert_sync::<di::Scope<P>>();
}
