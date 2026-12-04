//! A stateful mod of `Window`: a `Logger` component that counts resizes, shows the count when the
//! window renders, and reports the total when the window dies.

#![forbid(unsafe_code)]

use std::fmt::Write;

use di::Registry;
use editor_core::{Log, Render, Resized, Window};

pub struct Logger {
    pub resizes: u32,
    sink: Option<Log>,
}

impl Logger {
    pub fn new(sink: Option<Log>) -> Logger {
        Logger { resizes: 0, sink }
    }
}

impl Drop for Logger {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("logger: closed after {} resizes", self.resizes));
        }
    }
}

/// `sink` receives one line from each logger when its window dies.
pub fn register(registry: &mut Registry, sink: Option<Log>) {
    registry
        .attach(move |_, _: &mut Window| Logger::new(sink.clone()))
        .on(|_, logger, _: &mut Resized| logger.resizes += 1)
        .on(|_, logger, render: &mut Render| {
            let _ = write!(render.out, " resizes={}", logger.resizes);
        });
}
