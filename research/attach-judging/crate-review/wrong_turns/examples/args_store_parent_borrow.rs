//! Docs, base crate's role: "A hook cannot store a borrow of the parent or of its child in
//! [the arguments]."
use di::{Builder, Event};
use wrong_turns::{Logger, Window};

struct Titles;

impl Event for Titles {
    type Parent = Window;
    type Args<'a> = Vec<&'a str>;
}

fn main() {
    let mut builder = Builder::new();
    builder
        .attach(|_, _: &mut Window| Logger { resizes: 0 })
        .on::<Titles>(|_, window, _, titles| titles.push(&window.title));
    let registry = builder.build();
    let cx = registry.cx();
    let window = cx.create(Window::new("main"));
    let mut titles = Vec::new();
    cx.emit::<Titles>(&window, &mut titles);
}
