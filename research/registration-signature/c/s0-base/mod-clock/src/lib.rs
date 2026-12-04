//! A mod of `StatusBar`: adds the `clock` segment and attaches a `Clock` to the status bar.

#![forbid(unsafe_code)]

use editor_core::Log;
use mod_statusbar::StatusBar;

#[must_use = "a clock runs only while it rides along with a status bar"]
pub struct Clock {
    dropped: Option<Log>,
}

impl Drop for Clock {
    fn drop(&mut self) {
        if let Some(log) = &self.dropped {
            log.push("clock dropped");
        }
    }
}

pub struct ClockPlugin {
    pub dropped: Option<Log>,
}

impl di::Plugin for ClockPlugin {
    fn register(self, builder: &mut di::Builder) {
        let ClockPlugin { dropped } = self;
        builder.attach(move |_, bar: &mut StatusBar| {
            bar.segments.push("clock".to_string());
            Clock {
                dropped: dropped.clone(),
            }
        });
    }
}
