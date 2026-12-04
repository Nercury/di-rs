//! The floor: what the four mods do to a window, written by hand without `di`. One struct owns
//! the window, the logger, the status bar and the clock, and calls them directly.

use std::fmt::Write;

use editor_core::{Theme, Window};
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

pub struct Plain {
    // Field order is drop order, the same as the scope's: clock, status bar, logger, window.
    clock: Clock,
    bar: StatusBar,
    logger: Logger,
    window: Window,
}

impl Plain {
    pub fn new(mut window: Window) -> Plain {
        window.theme = Theme::Dark;
        let logger = Logger::new(None);
        let mut bar = StatusBar::new(None);
        bar.segments.push("clock".to_string());
        let clock = Clock::new(None);
        Plain { clock, bar, logger, window }
    }

    pub fn into_window(self) -> Window {
        let Plain { clock, bar, logger, window } = self;
        drop(clock);
        drop(bar);
        drop(logger);
        window
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.window.size = (width, height);
        self.logger.resizes += 1;
    }

    pub fn render(&mut self) -> String {
        let theme = match self.window.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let mut out = String::with_capacity(64);
        let _ = write!(out, "{} {}x{} {theme}", self.window.title, self.window.size.0, self.window.size.1);
        let _ = write!(out, " resizes={}", self.logger.resizes);
        out.push(' ');
        self.clock.refreshes += 1;
        out.push_str("status[");
        for (index, segment) in self.bar.segments.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(segment);
        }
        out.push(']');
        out
    }
}
