//! judge probe: a stateful mod of `Window` that is itself a parent (lean-erased).
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::rc::Rc;

use core::{Log, Window};
use di::Scope;

type FlushHook = Box<dyn Fn()>;

pub struct Autosave {
    /// Shown in the window's rendering. Mods of `Autosave` may change it.
    pub label: String,
    renders: Cell<u32>,
    dirty: Cell<bool>,
    flush_hooks: Vec<FlushHook>,
    sink: Option<Log>,
}

impl Autosave {
    fn new(sink: Option<Log>) -> Autosave {
        Autosave {
            label: "autosave".to_string(),
            renders: Cell::new(0),
            dirty: Cell::new(false),
            flush_hooks: Vec::new(),
            sink,
        }
    }

    pub fn renders(&self) -> u32 {
        self.renders.get()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.get()
    }

    /// Patch point for mods of `Autosave`: `hook` runs when a render finds the window dirty.
    pub fn on_flush(&mut self, hook: impl Fn() + 'static) {
        self.flush_hooks.push(Box::new(hook));
    }

    fn render_into(&self, out: &mut String) {
        out.push_str(&self.label);
        if self.dirty.replace(false) {
            out.push_str(":dirty");
            for hook in &self.flush_hooks {
                hook();
            }
        } else {
            out.push_str(":clean");
        }
        self.renders.set(self.renders.get() + 1);
    }
}

impl Drop for Autosave {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.push(format!("autosave: closed after {} renders", self.renders.get()));
        }
    }
}

/// The child a window's scope holds for its autosave.
pub type Attached = Rc<Scope<Autosave>>;

/// The autosave of `window`, with its own children.
pub fn of(window: &Scope<Window>) -> Option<&Scope<Autosave>> {
    window.child::<Attached>().map(|autosave| &**autosave)
}

pub fn register(builder: &mut di::Builder, sink: Option<Log>) {
    builder.attach(move |cx, window: &mut Window| -> Attached {
        let autosave = Rc::new(cx.create(Autosave::new(sink.clone())));
        let resized = Rc::downgrade(&autosave);
        window.on_resize(move |_, _| {
            if let Some(autosave) = resized.upgrade() {
                autosave.dirty.set(true);
            }
        });
        let rendered = Rc::downgrade(&autosave);
        window.on_render(move |out| {
            if let Some(autosave) = rendered.upgrade() {
                autosave.render_into(out);
            }
        });
        autosave
    });
}
