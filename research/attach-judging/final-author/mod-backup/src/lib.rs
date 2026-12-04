//! judge probe: a mod of `mod_autosave::Autosave`, a mod of a mod (attach).
#![forbid(unsafe_code)]

use std::cell::Cell;

use mod_autosave::{Autosave, Flushed, Log};

pub struct Backup {
    // `Flushed` is a shared event, because the render that emits it is one.
    flushes: Cell<u32>,
    sink: Option<Log>,
}

impl Backup {
    pub fn flushes(&self) -> u32 {
        self.flushes.get()
    }
}

impl Drop for Backup {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.push(format!("backup: closed after {} flushes", self.flushes.get()));
        }
    }
}

pub fn register(builder: &mut di::Builder, sink: Option<Log>) {
    builder
        .attach(move |_, autosave: &mut Autosave| {
            autosave.label.push_str("+backup");
            Backup { flushes: Cell::new(0), sink: sink.clone() }
        })
        .on::<Flushed>(|_, _, backup, _| backup.flushes.set(backup.flushes.get() + 1));
}
