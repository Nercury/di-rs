//! Mod author: a semicolon after the last expression of the constructor. The constructor then
//! returns `()`, which is the rule for a pure patch: the value is dropped inside the constructor
//! and nothing rides along. Hooks on such a mod are still accepted when they do not use the child.

use di::Builder;
use editor_core::{Log, Render, Window, WindowOps, open_window};

struct Session {
    log: Log,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.log.push("session closed");
    }
}

fn main() {
    let log = Log::new();
    let opened = log.clone();
    let mut builder = Builder::new();
    builder
        .attach(move |_, _: &mut Window| {
            opened.push("session opened");
            Session { log: opened.clone() };
        })
        .on::<Render>(|_, _, _, render| render.out.push_str(" session=open"));
    let registry = builder.build();
    let cx = registry.cx();
    let window = open_window(cx, "main");
    log.push("window in use");
    println!("render: {}", window.render(cx));
    println!("children: {} (wanted 1)", window.child_count());
    drop(window);
    println!("log: {:?} (wanted opened, in use, closed)", log.take());
    println!("OUTCOME silent, without a compiler warning: the value died in the constructor");
}
