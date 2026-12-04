//! A mod of `Window` with state: counts the resizes and shows the count in every rendering.

#![forbid(unsafe_code)]

use std::fmt::Write;

use editor_core::{Log, Render, Resized, Window};

#[must_use = "a logger counts only while it rides along with a window"]
pub struct Logger {
    pub resizes: u32,
    sink: Option<Log>,
}

impl Drop for Logger {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.push(format!("logger: closed after {} resizes", self.resizes));
        }
    }
}

/// `sink` receives the closing line of each logger.
/// Renders in the colours of `mod_palette`, and adds it.
pub struct LoggerPlugin {
    pub sink: Option<Log>,
}

impl di::Plugin for LoggerPlugin {
    fn register(self, builder: &mut di::Builder) {
        let LoggerPlugin { sink } = self;
        builder.add(mod_palette::PalettePlugin);
        builder
            .attach(move |_, _: &mut Window| Logger {
                resizes: 0,
                sink: sink.clone(),
            })
            .on_mut::<Resized>(|_, window, logger, resized| {
                if window.size != resized.from {
                    logger.resizes += 1;
                }
            })
            .on::<Render>(|_, _, logger, render| {
                let _ = write!(render.out, " resizes={}", logger.resizes);
            });
    }
}
