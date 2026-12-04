//! judge probe: the backup mod against the exclusive `Flushed` of `mod-autosave-plain`.
#![forbid(unsafe_code)]

use mod_autosave_plain::{Autosave, Flushed, Log};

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
            sink.push(format!("backup: closed after {} flushes", self.flushes));
        }
    }
}

pub fn register(builder: &mut di::Builder, sink: Option<Log>) {
    builder
        .attach(move |_, autosave: &mut Autosave| {
            autosave.label.push_str("+backup");
            Backup { flushes: 0, sink: sink.clone() }
        })
        .on_mut::<Flushed>(|_, _, backup, _| backup.flushes += 1);
}
