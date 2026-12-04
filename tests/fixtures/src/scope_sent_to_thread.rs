//! Threads share a registry, not scopes: a scope stays on the thread that created it. Control:
//! a context goes to another thread, which creates a scope of its own there. Rejected: a scope
//! that was created here goes to that thread.

use std::thread::{self, JoinHandle};

use di::{Cx, Scope};

pub struct Document {
    pub text: String,
}

#[cfg(not(feature = "scope_sent_to_thread"))]
pub fn count_children(cx: Cx<'static>, text: String) -> JoinHandle<usize> {
    thread::spawn(move || {
        let document = cx.create(Document { text });
        Scope::child_count(&document)
    })
}

#[cfg(feature = "scope_sent_to_thread")]
pub fn count_children(cx: Cx<'static>, text: String) -> JoinHandle<usize> {
    let document = cx.create(Document { text });
    thread::spawn(move || Scope::child_count(&document))
}
