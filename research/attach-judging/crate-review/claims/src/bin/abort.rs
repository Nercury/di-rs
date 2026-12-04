//! "A panic in a child's destructor ... If a second destructor panics during that unwind the
//! process aborts, as it does anywhere in Rust."
//!
//! Two children that both panic while they are dropped. Run by tests/abort.rs, which expects
//! this process to die before it prints `survived`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use di::Builder;

struct Bomb(&'static str);

impl Drop for Bomb {
    fn drop(&mut self) {
        eprintln!("drop {}", self.0);
        panic!("{} panicked while it was dropped", self.0);
    }
}

struct Older(#[allow(dead_code)] Bomb);
struct Newer(#[allow(dead_code)] Bomb);

fn main() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut u8| Older(Bomb("older")));
    builder.attach(|_, _: &mut u8| Newer(Bomb("newer")));
    let registry = builder.build();
    let scope = registry.cx().create(0u8);
    let caught = catch_unwind(AssertUnwindSafe(move || drop(scope)));
    println!("survived: {}", caught.is_err());
}
