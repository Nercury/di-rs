//! The `Children` handle of `Scope::parts` lent to a scoped thread: it is the children of the
//! scope without the parent, and stays with them. Control: the handle is used here, and the
//! parent, which `parts` lends next to it and which is `Send`, goes to the thread.

use std::thread;

use di::{Cx, Scope};

pub struct Doc(pub u64);

#[cfg(not(feature = "children_sent_to_scoped_thread"))]
pub fn split(cx: Cx<'_>) -> (u64, usize) {
    let mut doc = cx.create(Doc(1));
    let (parent, children) = Scope::parts(&mut doc);
    thread::scope(|threads| {
        let other = threads.spawn(move || {
            parent.0 += 1;
            parent.0
        });
        (other.join().unwrap(), children.len())
    })
}

#[cfg(feature = "children_sent_to_scoped_thread")]
pub fn split(cx: Cx<'_>) -> (u64, usize) {
    let mut doc = cx.create(Doc(1));
    let (parent, children) = Scope::parts(&mut doc);
    thread::scope(|threads| {
        let other = threads.spawn(move || children.len());
        parent.0 += 1;
        (parent.0, other.join().unwrap())
    })
}
