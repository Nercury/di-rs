//! A scope borrowed by a scoped thread: sharing needs `Sync`. Control: the scoped thread borrows
//! the registry and creates its own scope; and it may borrow the parent of a scope of another
//! thread, which is `Sync` here and is not the scope.

use std::thread;

use di::{Registry, Scope};

pub struct Doc(pub u64);

#[cfg(not(feature = "scope_shared_with_scoped_thread"))]
pub fn count(registry: &Registry) -> (usize, u64) {
    let doc = registry.cx().create(Doc(1));
    let parent: &Doc = &doc;
    thread::scope(|threads| {
        let other = threads.spawn(|| Scope::child_count(&registry.cx().create(Doc(2))));
        let lent = threads.spawn(move || parent.0);
        (other.join().unwrap(), lent.join().unwrap())
    })
}

#[cfg(feature = "scope_shared_with_scoped_thread")]
pub fn count(registry: &Registry) -> (usize, u64) {
    let doc = registry.cx().create(Doc(1));
    thread::scope(|threads| {
        let other = threads.spawn(|| Scope::child_count(&doc));
        (other.join().unwrap(), doc.0)
    })
}
