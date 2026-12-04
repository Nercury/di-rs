//! A mod of `StatusBar`, which `mod-statusbar` attaches to windows: adds the `clock` segment and
//! attaches a [`Clock`] to the status bar. `research/attach/mod-clock/src/lib.rs`, unchanged.

#![forbid(unsafe_code)]

use editor_core::Log;
use mod_statusbar::StatusBar;

#[must_use = "a clock ticks only while it rides along with a status bar"]
pub struct Clock {
    pub ticks: u64,
    /// Test scaffolding: receives `clock dropped`.
    dropped: Option<Log>,
}

impl Clock {
    /// `dropped` is test scaffolding.
    pub fn new(dropped: Option<Log>) -> Clock {
        Clock { ticks: 0, dropped }
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        if let Some(log) = &self.dropped {
            log.push("clock dropped");
        }
    }
}

/// Adds the `clock` segment to every status bar and attaches a [`Clock`] to it.
#[track_caller]
pub fn register(builder: &mut di::Builder, dropped: Option<Log>) {
    builder.attach(move |_, bar: &mut StatusBar| {
        bar.segments.push("clock".to_string());
        Clock::new(dropped.clone())
    });
}
