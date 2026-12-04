//! judge probe: a stateful mod of `Window` that is itself a parent (attach).
#![forbid(unsafe_code)]

use std::cell::Cell;

use di::{Cx, Event, Scope};
use editor_core::{Render, Resized, Window};

pub use editor_core::Log;

pub struct Autosave {
    /// Shown in the window's rendering. Mods of `Autosave` may change it.
    pub label: String,
    // `Render` is a shared event: its hooks get `&`, so what a render changes sits in cells.
    renders: Cell<u32>,
    dirty: Cell<bool>,
    sink: Option<Log>,
}

impl Autosave {
    fn new(sink: Option<Log>) -> Autosave {
        Autosave { label: "autosave".to_string(), renders: Cell::new(0), dirty: Cell::new(false), sink }
    }

    pub fn renders(&self) -> u32 {
        self.renders.get()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.get()
    }
}

impl Drop for Autosave {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.push(format!("autosave: closed after {} renders", self.renders.get()));
        }
    }
}

/// Emitted into an autosave's scope when a render finds the window dirty. Shared, because the
/// window renders through `&`.
pub enum Flushed {}

impl Event for Flushed {
    type Parent = Autosave;
    type Args<'a> = FlushedArgs;
}

#[non_exhaustive]
pub struct FlushedArgs;

fn render_into(cx: Cx<'_>, autosave: &Scope<Autosave>, out: &mut String) {
    out.push(' ');
    out.push_str(&autosave.label);
    if autosave.dirty.replace(false) {
        out.push_str(":dirty");
        autosave.emit::<Flushed>(cx, &mut FlushedArgs);
    } else {
        out.push_str(":clean");
    }
    autosave.renders.set(autosave.renders.get() + 1);
}

pub fn register(builder: &mut di::Builder, sink: Option<Log>) {
    builder
        .attach(move |cx, _: &mut Window| cx.create(Autosave::new(sink.clone())))
        .on_mut::<Resized>(|_, _, autosave, _| autosave.dirty.set(true))
        .on::<Render>(|cx, _, autosave, render| render_into(cx, autosave, render.out));
}
