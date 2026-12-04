//! Wrong turn: a hook counts its calls in a captured integer.
use di::Builder;
use wrong_turns::{Logger, Render, Window};

fn main() {
    let mut calls = 0u32;
    let mut builder = Builder::new();
    builder
        .attach(|_, _: &mut Window| Logger { resizes: 0 })
        .on::<Render>(move |_, _, _, _| calls += 1);
    let _registry = builder.build();
}
