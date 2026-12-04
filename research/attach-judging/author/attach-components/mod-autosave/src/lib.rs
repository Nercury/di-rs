//! judge probe: a stateful mod of `Window` that is itself a parent (components).
#![forbid(unsafe_code)]

use di::{Registry, Scope};
use editor_core::{Render, Resized, Window};

pub use editor_core::Log;

pub struct Autosave {
    /// Shown in the window's rendering. Mods of `Autosave` may change it.
    pub label: String,
    renders: u32,
    dirty: bool,
    sink: Option<Log>,
}

impl Autosave {
    fn new(sink: Option<Log>) -> Autosave {
        Autosave { label: "autosave".to_string(), renders: 0, dirty: false, sink }
    }

    pub fn renders(&self) -> u32 {
        self.renders
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
}

impl Drop for Autosave {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("autosave: closed after {} renders", self.renders));
        }
    }
}

/// Emitted into an autosave's scope when a render finds the window dirty.
#[non_exhaustive]
pub struct Flushed;

fn render_into(autosave: &mut Scope<Autosave>, out: &mut String) {
    out.push(' ');
    out.push_str(&autosave.label);
    if std::mem::take(&mut autosave.dirty) {
        out.push_str(":dirty");
        autosave.emit(&mut Flushed);
    } else {
        out.push_str(":clean");
    }
    autosave.renders += 1;
}

pub fn register(registry: &mut Registry, sink: Option<Log>) {
    registry
        .attach(move |registry, _: &mut Window| registry.create(Autosave::new(sink.clone())))
        .on(|_, autosave, _: &mut Resized| autosave.dirty = true)
        .on(|_, autosave, render: &mut Render| render_into(autosave, &mut render.out));
}
