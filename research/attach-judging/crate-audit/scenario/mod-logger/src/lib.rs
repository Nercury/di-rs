//! A stateful mod of `Window`: counts resizes, shows the count in every rendering, and reports
//! it when the window dies. `research/attach/mod-logger/src/lib.rs`, unchanged: the `Log` it
//! captures is the `Send + Sync` one of the `editor-core` of this directory.

#![forbid(unsafe_code)]

use std::fmt::Write;

use editor_core::{Log, Render, Resized, Window};

#[must_use = "a logger counts only while it rides along with a window"]
pub struct Logger {
    pub resizes: u32,
    sink: Option<Log>,
}

impl Logger {
    /// `sink` receives the closing line when the logger is dropped.
    pub fn new(sink: Option<Log>) -> Logger {
        Logger { resizes: 0, sink }
    }
}

impl Drop for Logger {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.push(format!("logger: closed after {} resizes", self.resizes));
        }
    }
}

/// Attaches a [`Logger`] to every window. `sink` receives the closing line of each logger.
#[track_caller]
pub fn register(builder: &mut di::Builder, sink: Option<Log>) {
    builder
        .attach(move |_, _: &mut Window| Logger::new(sink.clone()))
        .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
        .on::<Render>(|_, _, logger, render| {
            let _ = write!(render.out, " resizes={}", logger.resizes);
        });
}
