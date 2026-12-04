//! A scope sent through a channel to another thread. Control: the parent is taken out of its
//! scope (which drops the children here) and sent.

use std::sync::mpsc;
use std::thread;

use di::{Cx, Scope};

pub struct Doc(pub u64);

#[cfg(not(feature = "scope_sent_through_channel"))]
pub fn send(cx: Cx<'static>) -> u64 {
    let (sender, receiver) = mpsc::channel::<Doc>();
    let worker = thread::spawn(move || receiver.recv().map_or(0, |doc| doc.0));
    let _ = sender.send(Scope::into_parent(cx.create(Doc(1))));
    worker.join().unwrap()
}

#[cfg(feature = "scope_sent_through_channel")]
pub fn send(cx: Cx<'static>) -> u64 {
    let (sender, receiver) = mpsc::channel::<Scope<Doc>>();
    let worker = thread::spawn(move || receiver.recv().map_or(0, |doc| doc.0));
    let _ = sender.send(cx.create(Doc(1)));
    worker.join().unwrap()
}
