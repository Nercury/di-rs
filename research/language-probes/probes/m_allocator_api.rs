//! The allocator API is stable since 1.100: `Box::new_in`, `Vec::new_in`, `Global`, `System`,
//! and `Box<dyn Any, A>` unsizing and downcasting with a custom allocator parameter. A scope
//! could allocate its children from a per-scope allocator without nightly (implementing the
//! `Allocator` trait itself is still `unsafe`).
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::alloc::{Global, System};
use std::any::Any;

fn main() {
    let boxed: Box<u64, System> = Box::new_in(7, System);
    let mut bytes: Vec<u8, &Global> = Vec::new_in(&Global);
    bytes.push(1);
    let erased: Box<dyn Any, System> = Box::new_in(String::from("child"), System);
    let back: Box<String, System> = erased.downcast::<String>().expect("stored a String");
    assert_eq!((*boxed, bytes.len(), back.as_str()), (7, 1, "child"));
    println!("RESULT Box::new_in(System) = {}; Vec::new_in(&Global).len() = {}; Box<dyn Any, System> downcast = {:?}", boxed, bytes.len(), back);
}
