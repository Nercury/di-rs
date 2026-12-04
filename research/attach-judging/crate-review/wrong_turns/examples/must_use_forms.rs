//! Question: for which forms of "created and dropped where it stands" does the compiler warn?
//! Compiled with the lint denied, so that every form that is caught is an error with its line.
#![deny(unused_must_use)]
use di::{Builder, Cx};
use wrong_turns::Window;

struct Bar;

fn forms(cx: Cx<'_>, wanted: bool) {
    cx.create(Bar); // FORM statement
    Box::new(cx.create(Bar)); // FORM box
    Some(cx.create(Bar)); // FORM option
    wanted.then(|| cx.create(Bar)); // FORM then
    (cx.create(Bar), 1); // FORM tuple
    [cx.create(Bar)]; // FORM array
    vec![cx.create(Bar)]; // FORM vec
    std::rc::Rc::new(cx.create(Bar)); // FORM rc
    Ok::<_, ()>(cx.create(Bar)); // FORM result
    let _ = cx.create(Bar); // FORM let underscore
    std::cell::RefCell::new(cx.create(Bar)); // FORM refcell
}

fn main() {
    let mut builder = Builder::new();
    // The stray `;` of the docs: the constructor returns `()`.
    builder.attach(|cx, _: &mut Window| {
        cx.create(Bar); // FORM constructor statement
    });
    builder.attach(|cx, window: &mut Window| {
        window.dark.then(|| cx.create(Bar)); // FORM constructor then
    });
    let registry = builder.build();
    forms(registry.cx(), true);
}
