//! A scope behind `Arc<Mutex<..>>`, handed to another thread: a mutex is `Sync` only for what
//! is `Send`. Control: the same with the parent alone.

use std::sync::{Arc, Mutex};
use std::thread;

use di::{Cx, Scope};

pub struct Doc(pub u64);

#[cfg(not(feature = "scope_in_mutex_to_thread"))]
pub fn share(cx: Cx<'static>) -> u64 {
    let shared = Arc::new(Mutex::new(Scope::into_parent(cx.create(Doc(1)))));
    let other = Arc::clone(&shared);
    thread::spawn(move || other.lock().unwrap().0).join().unwrap()
}

#[cfg(feature = "scope_in_mutex_to_thread")]
pub fn share(cx: Cx<'static>) -> u64 {
    let shared = Arc::new(Mutex::new(cx.create(Doc(1))));
    let other = Arc::clone(&shared);
    thread::spawn(move || other.lock().unwrap().0).join().unwrap()
}
