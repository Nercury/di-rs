//! A stateful mod of `Window`: counts resizes, shows the count in every rendering, and reports it
//! when the window dies.
//!
//! The count is written and read by two hooks that live inside the window, and read by the
//! [`Logger`] that lives in the window's scope. The window cannot see the children of its scope,
//! so the three share the count through an `Rc<Cell<u32>>`.

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::fmt::Write;
use std::rc::Rc;

use core::{Log, Window};

/// The logger's child in a window's scope.
pub struct Logger {
    resizes: Rc<Cell<u32>>,
    sink: Option<Log>,
}

impl Logger {
    pub fn resizes(&self) -> u32 {
        self.resizes.get()
    }
}

impl Drop for Logger {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.push(format!("logger: closed after {} resizes", self.resizes.get()));
        }
    }
}

/// JUDGE: the key of this mod.
pub struct LoggerMod;

/// Attaches a [`Logger`] to every window. `sink` receives the closing line of each logger.
pub fn register(builder: &mut di::Builder, sink: Option<Log>) {
    builder.attach_as(LoggerMod, move |_, window: &mut Window| {
        let resizes = Rc::new(Cell::new(0));
        let counted = resizes.clone();
        window.on_resize(move |_, _| counted.set(counted.get() + 1));
        let shown = resizes.clone();
        window.on_render(move |out| {
            let _ = write!(out, "resizes={}", shown.get());
        });
        Logger { resizes, sink: sink.clone() }
    });
}
