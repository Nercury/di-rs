//! judge probe: the autosave mod as it could be written if rendering were an exclusive event
//! (here `ext_repaint::Rendered`, added to `Window` by a third crate): a plain struct.
#![forbid(unsafe_code)]

use di::{Cx, EventMut, Scope};
use editor_core::{Resized, Window};
use ext_repaint::Rendered;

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
            sink.push(format!("autosave: closed after {} renders", self.renders));
        }
    }
}

/// Emitted into an autosave's scope when a render finds the window dirty.
pub enum Flushed {}

impl EventMut for Flushed {
    type Parent = Autosave;
    type Args<'a> = FlushedArgs;
}

#[non_exhaustive]
pub struct FlushedArgs;

fn render_into(cx: Cx<'_>, autosave: &mut Scope<Autosave>, out: &mut String) {
    out.push(' ');
    out.push_str(&autosave.label);
    if std::mem::take(&mut autosave.dirty) {
        out.push_str(":dirty");
        autosave.emit_mut::<Flushed>(cx, &mut FlushedArgs);
    } else {
        out.push_str(":clean");
    }
    autosave.renders += 1;
}

pub fn register(builder: &mut di::Builder, sink: Option<Log>) {
    builder
        .attach(move |cx, _: &mut Window| cx.create(Autosave::new(sink.clone())))
        .on_mut::<Resized>(|_, _, autosave, _| autosave.dirty = true)
        .on_mut::<Rendered>(|cx, _, autosave, render| render_into(cx, autosave, render.out));
}
