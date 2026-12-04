//! A scope moved into a thread that is spawned. Control: the context goes, and the thread
//! creates its own scope. The parent type is `Send + Sync`.

use std::thread::{self, JoinHandle};

use di::{Cx, Scope};

pub struct Doc(pub u64);

#[cfg(not(feature = "scope_moved_to_thread"))]
pub fn count(cx: Cx<'static>) -> JoinHandle<usize> {
    thread::spawn(move || {
        let doc = cx.create(Doc(1));
        Scope::child_count(&doc)
    })
}

#[cfg(feature = "scope_moved_to_thread")]
pub fn count(cx: Cx<'static>) -> JoinHandle<usize> {
    let doc = cx.create(Doc(1));
    thread::spawn(move || Scope::child_count(&doc))
}
