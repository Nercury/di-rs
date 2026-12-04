//! judge probe: a mod of `mod_autosave::Autosave`, a mod of a mod (embedded-slot).
#![forbid(unsafe_code)]

use std::cell::Cell;

use di::Registry;
use editor_core::probe::Sink;
use mod_autosave::{Autosave, AutosaveMod};

pub struct Backup {
    flushes: Cell<u32>,
    sink: Option<Sink>,
}

impl Backup {
    pub fn flushes(&self) -> u32 {
        self.flushes.get()
    }
}

impl AutosaveMod for Backup {
    fn on_flush(&self) {
        self.flushes.set(self.flushes.get() + 1);
    }
}

impl Drop for Backup {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("backup: closed after {} flushes", self.flushes.get()));
        }
    }
}

pub fn register(registry: &mut Registry, sink: Option<Sink>) {
    registry.attach(move |_, autosave: &mut Autosave| {
        autosave.label.push_str("+backup");
        Backup { flushes: Cell::new(0), sink: sink.clone() }
    });
}
