//! A stateful mod of `Window`: it counts resizes, shows the count in the rendered line, and
//! writes a closing line when the window dies.
//!
//! The count is a plain field. The window calls [`WindowMod`] on the logger from inside its own
//! `resize` and `render`, so nothing is shared and there is no `Rc`.

#![forbid(unsafe_code)]

use std::fmt::Write as _;

use di::Registry;
use editor_core::probe::Sink;
use editor_core::{Window, WindowBody, WindowMod};

pub struct Logger {
    resizes: u32,
    sink: Option<Sink>,
}

impl Logger {
    pub fn resizes(&self) -> u32 {
        self.resizes
    }
}

impl WindowMod for Logger {
    fn on_resize(&mut self, _window: &mut WindowBody<'_>, _from: (u32, u32)) {
        self.resizes += 1;
    }

    fn render(&self, _window: &Window, out: &mut String) {
        let _ = write!(out, " resizes={}", self.resizes);
    }
}

impl Drop for Logger {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("logger: closed after {} resizes", self.resizes));
        }
    }
}

/// Attaches a [`Logger`] to every window. The closing line goes to `sink` if one is given.
pub fn register(registry: &mut Registry, sink: Option<Sink>) {
    registry.attach(move |_, _: &mut Window| Logger { resizes: 0, sink: sink.clone() });
}
