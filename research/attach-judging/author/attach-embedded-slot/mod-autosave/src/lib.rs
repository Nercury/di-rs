//! judge probe: a stateful mod of `Window` that is itself a parent (embedded-slot).
#![forbid(unsafe_code)]

use std::any::Any;
use std::cell::Cell;

use di::{Host, Registry, Slot};
use editor_core::probe::Sink;
use editor_core::{Window, WindowBody, WindowMod};

pub struct Autosave {
    // The first field, so that the autosave's mods are dropped before the fields below.
    mods: Slot<dyn AutosaveMod>,
    /// Shown in the window's rendering. Mods of `Autosave` may change it.
    pub label: String,
    // `WindowMod::render` takes `&self`, so what a render changes sits in cells.
    renders: Cell<u32>,
    dirty: Cell<bool>,
    sink: Option<Sink>,
}

/// What a mod of [`Autosave`] implements.
pub trait AutosaveMod: Any {
    /// Called when a render finds the window dirty. `&self`, because the window renders through
    /// `&self`.
    fn on_flush(&self) {}
}

di::contract!(AutosaveMod);

impl Host for Autosave {
    type Mod = dyn AutosaveMod;

    fn slot(&mut self) -> &mut Slot<dyn AutosaveMod> {
        &mut self.mods
    }
}

impl Autosave {
    pub fn renders(&self) -> u32 {
        self.renders.get()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.get()
    }

    pub fn get_mod<T: AutosaveMod>(&self) -> Option<&T> {
        self.mods.get()
    }
}

impl WindowMod for Autosave {
    fn on_resize(&mut self, _window: &mut WindowBody<'_>, _from: (u32, u32)) {
        self.dirty.set(true);
    }

    fn render(&self, _window: &Window, out: &mut String) {
        out.push(' ');
        out.push_str(&self.label);
        if self.dirty.replace(false) {
            out.push_str(":dirty");
            for m in self.mods.iter() {
                m.on_flush();
            }
        } else {
            out.push_str(":clean");
        }
        self.renders.set(self.renders.get() + 1);
    }
}

impl Drop for Autosave {
    fn drop(&mut self) {
        // A parent with its own `Drop` runs it while its mods are alive unless it clears the slot.
        self.mods.clear();
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("autosave: closed after {} renders", self.renders.get()));
        }
    }
}

pub fn register(registry: &mut Registry, sink: Option<Sink>) {
    registry.attach(move |registry, _: &mut Window| {
        registry.build(|mods| Autosave {
            mods,
            label: "autosave".to_owned(),
            renders: Cell::new(0),
            dirty: Cell::new(false),
            sink: sink.clone(),
        })
    });
}
