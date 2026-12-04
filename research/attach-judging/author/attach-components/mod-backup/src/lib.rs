//! judge probe: a mod of `mod_autosave::Autosave`, a mod of a mod (components).
#![forbid(unsafe_code)]

use di::Registry;
use mod_autosave::{Autosave, Flushed, Log};

pub struct Backup {
    flushes: u32,
    sink: Option<Log>,
}

impl Backup {
    pub fn flushes(&self) -> u32 {
        self.flushes
    }
}

impl Drop for Backup {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("backup: closed after {} flushes", self.flushes));
        }
    }
}

pub fn register(registry: &mut Registry, sink: Option<Log>) {
    registry
        .attach(move |_, autosave: &mut Autosave| {
            autosave.label.push_str("+backup");
            Backup { flushes: 0, sink: sink.clone() }
        })
        .on(|_, backup, _: &mut Flushed| backup.flushes += 1);
}
