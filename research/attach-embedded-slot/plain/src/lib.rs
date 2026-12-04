//! The editor scenario with all four mods, written by hand without di: one struct owns the
//! window, the logger state, the status bar and the clock, and every call is direct. This is the
//! floor the measurements compare against.
//!
//! It lives in its own crate so that, like `Window` in `core`, its methods are called across a
//! crate boundary by the harness.

#![forbid(unsafe_code)]

use std::fmt::Write as _;

use editor_core::probe::{DropNote, Sink};
use editor_core::{DEFAULT_SIZE, RENDER_CAPACITY, Theme};

pub struct Editor {
    // Declared in the order the scenario drops them: clock, status bar, logger, window.
    clock: Clock,
    status: StatusBar,
    logger: Logger,
    window: Window,
}

pub struct Window {
    pub title: String,
    pub size: (u32, u32),
    pub theme: Theme,
    pub dropped: DropNote,
}

pub struct Logger {
    resizes: u32,
    sink: Option<Sink>,
}

pub struct StatusBar {
    pub segments: Vec<String>,
    #[allow(dead_code)] // held only to be dropped
    dropped: DropNote,
}

pub struct Clock {
    pub ticks: u64,
    #[allow(dead_code)] // held only to be dropped
    dropped: DropNote,
}

impl Drop for Logger {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("logger: closed after {} resizes", self.resizes));
        }
    }
}

impl Editor {
    /// What `open_window` gives with the theme, logger, status bar and clock mods registered.
    pub fn open(title: impl Into<String>, sink: Option<&Sink>) -> Editor {
        let window = Window {
            title: title.into(),
            size: DEFAULT_SIZE,
            theme: Theme::Dark,
            dropped: DropNote::new("window", sink),
        };
        let logger = Logger { resizes: 0, sink: sink.cloned() };
        let mut status = StatusBar { segments: Vec::new(), dropped: DropNote::new("statusbar", sink) };
        status.segments.push("clock".to_owned());
        let clock = Clock { ticks: 0, dropped: DropNote::new("clock", sink) };
        Editor { clock, status, logger, window }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.window.size = (width, height);
        self.logger.resizes += 1;
    }

    pub fn render(&self) -> String {
        let mut out = String::with_capacity(RENDER_CAPACITY);
        let (width, height) = self.window.size;
        let _ = write!(out, "[{}] {width}x{height} {}", self.window.title, self.window.theme.name());
        let _ = write!(out, " resizes={}", self.logger.resizes);
        out.push_str(" status[");
        for (index, segment) in self.status.segments.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(segment);
        }
        out.push(']');
        out
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    pub fn window_mut(&mut self) -> &mut Window {
        &mut self.window
    }

    pub fn clock(&self) -> &Clock {
        &self.clock
    }
}
