// Mistake: the hooks keep a strong `Rc` to a value that should die with the scope.
use std::cell::Cell;
use std::rc::Rc;

use core::{Log, Window};
use di::{Builder, Scope};

struct Saver {
    dirty: Cell<bool>,
    log: Log,
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.log.push("saver dropped");
    }
}

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_logger::register(&mut builder, Some(log.clone()));
    builder.attach({
        let log = log.clone();
        move |cx, window: &mut Window| -> Rc<Scope<Saver>> {
            let saver = Rc::new(cx.create(Saver { dirty: Cell::new(false), log: log.clone() }));
            let resized = saver.clone(); // should have been Rc::downgrade(&saver)
            window.on_resize(move |_, _| resized.dirty.set(true));
            let rendered = saver.clone();
            window.on_render(move |out| out.push_str(if rendered.dirty.replace(false) { "dirty" } else { "clean" }));
            saver
        }
    });
    let registry = builder.build();
    let mut window = core::open_window(registry.cx(), "main");
    window.log_drop(log.clone());
    window.resize(1, 1);
    println!("render: {}", window.render());
    let window: Window = window.into_parent();
    println!("after into_parent: {:?}", log.take());
    drop(window);
    println!("after dropping the window: {:?}", log.take());
}
