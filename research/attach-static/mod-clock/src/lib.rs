//! A mod of a mod: it mods `mod_statusbar::StatusBar`, which itself rides along with a window.
//! This crate depends on `mod-statusbar` and knows nothing about windows.

#![forbid(unsafe_code)]

use di::{Attach, Mod};
use mod_statusbar::{Sink, StatusBar};

/// The value riding along with a status bar.
pub struct Clock {
    pub ticks: u32,
    drop_log: Option<Sink>,
}

impl Clock {
    /// Test scaffolding: with a sink, the clock writes "clock" into it when dropped.
    pub fn new(drop_log: Option<Sink>) -> Self {
        Clock { ticks: 0, drop_log }
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        if let Some(sink) = &self.drop_log {
            sink.borrow_mut().push("clock".to_string());
        }
    }
}

/// The mod of [`StatusBar`]: adds the "clock" segment and attaches a [`Clock`].
pub struct AttachClock {
    drop_log: Option<Sink>,
}

impl<C> Mod<StatusBar, C> for AttachClock {
    type Child = Clock;

    fn attach(&self, bar: &mut StatusBar, _cx: &C) -> Clock {
        bar.segments.push("clock".to_string());
        Clock::new(self.drop_log.clone())
    }
}

/// This crate's registration.
pub fn register(drop_log: Option<Sink>) -> Attach<StatusBar, AttachClock> {
    di::attach(AttachClock { drop_log })
}
