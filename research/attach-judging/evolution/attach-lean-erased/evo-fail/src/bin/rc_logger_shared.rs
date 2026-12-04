//! Must not compile: the scenario's logger as written (state shared through Rc<Cell>) in the
//! cross-thread mode.
use std::cell::Cell;
use std::rc::Rc;

use evo_threads::{Builder, Shared};

struct Window {
    hooks: Vec<Box<dyn FnMut(u32, u32) + Send>>,
}

struct Logger(#[allow(dead_code)] Rc<Cell<u32>>);

fn main() {
    let mut builder = Builder::<Shared>::new();
    builder.attach(|_, window: &mut Window| {
        let resizes = Rc::new(Cell::new(0));
        let counted = resizes.clone();
        window.hooks.push(Box::new(move |_, _| counted.set(counted.get() + 1)));
        Logger(resizes)
    });
}
