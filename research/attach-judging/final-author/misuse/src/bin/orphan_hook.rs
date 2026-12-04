//! Mod author: a hook for an event nobody emits. Here an event of `Window` that a crate declared
//! and no behaviour emits; the same happens when the app calls core's `render` although a third
//! crate's `repaint` is what emits the event (see `judge-plain`).

use std::cell::Cell;
use std::rc::Rc;

use di::{Builder, Event};
use editor_core::{Window, WindowOps, open_window};

/// Declared by some crate; no behaviour emits it.
enum Closing {}

impl Event for Closing {
    type Parent = Window;
    type Args<'a> = ();
}

fn main() {
    let ran = Rc::new(Cell::new(0));
    let counted = ran.clone();
    let mut builder = Builder::new();
    builder.on::<Closing>(move |_, _, _| counted.set(counted.get() + 1));
    let registry = builder.build();
    let cx = registry.cx();
    let mut window = open_window(cx, "main");
    window.resize(cx, 1, 1);
    println!("render: {}", window.render(cx));
    drop(window);
    println!("the hook ran {} times", ran.get());
    println!("OUTCOME silent: the hook was accepted and never ran");
}
