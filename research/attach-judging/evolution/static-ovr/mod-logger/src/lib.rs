//! A stateful mod of `core::Window`: its state rides along with each window, is updated by the
//! window's `resized` hook, shows in the window's rendering, and reports when the window dies.

#![forbid(unsafe_code)]

use std::fmt::Write;

use core::{Sink, Window, WindowMod};
use di::{Attach, Mod};

/// The mod: attaches a [`ResizeLog`] to every window. It holds what was given at registration.
pub struct Logger {
    sink: Option<Sink>,
}

/// The value riding along with a window: counts its resizes.
pub struct ResizeLog {
    pub resizes: u32,
    sink: Option<Sink>,
}

impl ResizeLog {
    pub fn new(sink: Option<Sink>) -> Self {
        ResizeLog { resizes: 0, sink }
    }
}

impl<C> Mod<Window, C> for Logger {
    type Child = ResizeLog;

    fn attach(&self, _window: &mut Window, _cx: &C) -> ResizeLog {
        ResizeLog::new(self.sink.clone())
    }
}

impl WindowMod for ResizeLog {
    fn resized(&mut self, _window: &mut Window) {
        self.resizes += 1;
    }

    fn render(&self, _window: &Window, out: &mut String) {
        let _ = write!(out, " resizes={}", self.resizes);
    }
}

impl Drop for ResizeLog {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("logger: closed after {} resizes", self.resizes));
        }
    }
}

/// This crate's registration. With a sink, every window's log writes "logger: closed after N
/// resizes" into it when the window dies.
pub fn register(sink: Option<Sink>) -> Attach<Window, Logger> {
    di::attach(Logger { sink })
}
