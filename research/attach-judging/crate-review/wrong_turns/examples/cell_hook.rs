//! Wrong turn: a hook counts its calls in a captured `Cell`.
use std::cell::Cell;

use di::Builder;
use wrong_turns::{Render, Window};

fn main() {
    let calls = Cell::new(0u32);
    let mut builder = Builder::new();
    builder.on::<Render>(move |_, _: &Window, _| calls.set(calls.get() + 1));
    let _registry = builder.build();
}
