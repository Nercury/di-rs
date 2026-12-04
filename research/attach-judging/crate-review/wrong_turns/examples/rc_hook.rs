//! Wrong turn: a registered hook writes to a captured `Rc<RefCell<..>>`.
use std::cell::RefCell;
use std::rc::Rc;

use di::Builder;
use wrong_turns::{Logger, Render, Window};

fn main() {
    let sink = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut builder = Builder::new();
    let for_hook = Rc::clone(&sink);
    builder
        .attach(|_, _: &mut Window| Logger { resizes: 0 })
        .on::<Render>(move |_, window, _, _| for_hook.borrow_mut().push(window.title.clone()));
    let _registry = builder.build();
}
