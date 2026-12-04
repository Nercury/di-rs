//! judge probe: a mod of `mod_autosave::Autosave`, a mod of a mod (lean-erased).
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::rc::Rc;

use core::Log;
use mod_autosave::Autosave;

pub struct Backup {
    flushes: Rc<Cell<u32>>,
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
    builder.attach(move |_, autosave: &mut Autosave| {
        autosave.label.push_str("+backup");
        let flushes = Rc::new(Cell::new(0));
        let counted = flushes.clone();
        autosave.on_flush(move || counted.set(counted.get() + 1));
        Backup { flushes, sink: sink.clone() }
    });
}
