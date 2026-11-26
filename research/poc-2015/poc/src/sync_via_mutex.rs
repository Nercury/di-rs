//! Check 4, option "children behind a std Mutex": `Scope<T>: Sync` while children are only `Send`.
//!
//! `Mutex<X>` is `Sync` when `X: Send`, so `MutexScope<T>` is `Sync` exactly when `T: Sync`, with no
//! `unsafe` anywhere outside std. Creating and dropping a scope never takes the lock: the children
//! are built before they are wrapped, and `Mutex` drops its content without locking. Only shared
//! access to the children (`&MutexScope`) locks; exclusive access (`&mut`) goes through `get_mut`.
//! The price is the size of the lock and poison flag inside every scope (printed by check 4 and 5).
//! The file uses only std, so compile-check fixtures can include it with `#[path]`.

use std::any::Any;
use std::sync::Mutex;

use crate::send;

#[derive(Debug)]
pub struct MutexScope<T> {
    pub obj: T,
    childs: Mutex<Vec<Box<dyn Any + Send>>>,
}

impl<T> From<send::Scope<T>> for MutexScope<T> {
    fn from(scope: send::Scope<T>) -> Self {
        let (obj, childs) = scope.into_parts();
        MutexScope { obj, childs: Mutex::new(childs) }
    }
}

impl<T> MutexScope<T> {
    /// Shared access to the children has to lock.
    pub fn child_count(&self) -> usize {
        self.childs.lock().unwrap().len()
    }

    /// Exclusive access to the children does not lock.
    pub fn child_count_mut(&mut self) -> usize {
        self.childs.get_mut().unwrap().len()
    }
}
