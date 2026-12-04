//! A mod of `StatusBar`, which `mod-statusbar` attaches to windows: adds the `clock` segment and
//! attaches a [`Clock`] to the status bar. A mod of a mod.

#![forbid(unsafe_code)]

use core::Log;
use mod_statusbar::StatusBar;

/// The clock's child in a status bar's scope.
pub struct Clock {
    pub ticks: u64,
    /// Test scaffolding: receives `clock dropped`.
    drop_log: Option<Log>,
}

impl Clock {
    /// `drop_log` is test scaffolding.
    pub fn new(drop_log: Option<Log>) -> Clock {
        Clock { ticks: 0, drop_log }
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        if let Some(log) = &self.drop_log {
            log.push("clock dropped");
        }
    }
}

/// JUDGE: the key of this mod.
pub struct ClockMod;

pub fn register(builder: &mut di::Builder, drop_log: Option<Log>) {
    builder.attach_as(ClockMod, move |_, bar: &mut StatusBar| {
        bar.segments.push("clock".to_string());
        Clock::new(drop_log.clone())
    });
}
