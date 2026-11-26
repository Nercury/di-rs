//! Type-erased storage with `Box<dyn Any + Send + Sync>` and `Arc<dyn Any + Send + Sync>` works
//! on stable: `downcast` recovers the concrete type (returning the original on a mismatch), so a
//! `TypeId`-keyed registry needs no unsafe code.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::any::Any;
use std::sync::Arc;

fn main() {
    let boxed: Box<dyn Any + Send + Sync> = Box::new(String::from("postgres://db"));
    let url: Box<String> = boxed.downcast::<String>().expect("stored a String");

    let shared: Arc<dyn Any + Send + Sync> = Arc::new(7u32);
    let number: Arc<u32> = Arc::clone(&shared).downcast::<u32>().expect("stored a u32");
    let mismatch_returns_original = shared.downcast::<u64>().is_err();

    assert_eq!(*url, "postgres://db");
    assert_eq!(*number, 7);
    assert!(mismatch_returns_original);
    println!("RESULT Box<dyn Any + Send + Sync>::downcast::<String> = {url:?}");
    println!("RESULT Arc<dyn Any + Send + Sync>::downcast::<u32> = {number}; wrong type rejected = {mismatch_returns_original}");
}
