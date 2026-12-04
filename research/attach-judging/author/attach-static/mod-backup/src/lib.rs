//! judge probe: a mod of `mod_autosave::Autosave`, a mod of a mod (static).
#![forbid(unsafe_code)]

use std::cell::Cell;

use di::{Attach, Mod};
use mod_autosave::{Autosave, AutosaveMod, Sink};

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
    fn flushed(&self) {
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

/// The mod of [`Autosave`].
pub struct AttachBackup {
    sink: Option<Sink>,
}

impl<C> Mod<Autosave, C> for AttachBackup {
    type Child = Backup;

    fn attach(&self, autosave: &mut Autosave, _cx: &C) -> Backup {
        autosave.label.push_str("+backup");
        Backup { flushes: Cell::new(0), sink: self.sink.clone() }
    }
}

pub fn register(sink: Option<Sink>) -> Attach<Autosave, AttachBackup> {
    di::attach(AttachBackup { sink })
}
