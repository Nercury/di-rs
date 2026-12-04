//! Check 4, option "children behind `sync_wrapper::SyncWrapper`": `Scope<T>: Sync` while children are
//! only `Send`, at zero size and runtime cost.
//!
//! `SyncWrapper<X>` is `#[repr(transparent)]` and `Sync` for every `X`, because through `&SyncWrapper`
//! nothing can be reached; only `&mut` and owned access exist (`get_mut`, `into_inner`). That is the
//! same contract as `std::sync::SyncView` (named `Exclusive` before), which is stable only from Rust
//! 1.101 (see the `check4_sync_view.rs` compile check). This crate has no `unsafe`; the dependency
//! has one `unsafe impl<T> Sync for SyncWrapper<T> {}` (sync_wrapper 1.0.2, src/lib.rs:167).

use std::any::Any;

use sync_wrapper::SyncWrapper;

use crate::send;

pub struct WrapperScope<T> {
    pub obj: T,
    childs: SyncWrapper<Vec<Box<dyn Any + Send>>>,
}

impl<T> From<send::Scope<T>> for WrapperScope<T> {
    fn from(scope: send::Scope<T>) -> Self {
        let (obj, childs) = scope.into_parts();
        WrapperScope { obj, childs: SyncWrapper::new(childs) }
    }
}

impl<T> WrapperScope<T> {
    /// Only exclusive access reaches the children; there is no `&self` way to them.
    pub fn child_count_mut(&mut self) -> usize {
        self.childs.get_mut().len()
    }
}
