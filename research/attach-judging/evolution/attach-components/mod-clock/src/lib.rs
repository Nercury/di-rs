//! A mod of `StatusBar`, which is itself a mod of `Window`: it adds the segment "clock" and
//! attaches a `Clock` to every status bar. This crate knows `mod-statusbar` and not the reverse.

#![forbid(unsafe_code)]

use di::Registry;
use mod_statusbar::{Log, Refresh, StatusBar};

pub struct Clock {
    /// How often the status bar asked its mods to refresh.
    pub refreshes: u32,
    /// Test scaffolding: where the clock records that it was dropped.
    dropped: Option<Log>,
}

impl Clock {
    pub fn new(dropped: Option<Log>) -> Clock {
        Clock { refreshes: 0, dropped }
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        if let Some(log) = &self.dropped {
            log.borrow_mut().push("clock".to_string());
        }
    }
}

/// `dropped` receives "clock" from each clock when it dies.
pub fn register(registry: &mut Registry, dropped: Option<Log>) {
    registry
        .attach(move |_, bar: &mut StatusBar| {
            bar.segments.push("clock".to_string());
            Clock::new(dropped.clone())
        })
        .on(|_, clock, _: &mut Refresh| clock.refreshes += 1);
}
