//! The base crate: `Window` as plain data, its two events, and the behaviour that emits them.

#![forbid(unsafe_code)]

use std::fmt::Write;
use std::sync::{Arc, Mutex, PoisonError};

use di::{Cx, Event, EventMut, Scope};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

pub struct Window {
    pub title: String,
    pub size: (u32, u32),
    pub theme: Theme,
    dropped: Option<Log>,
}

impl Window {
    pub const DEFAULT_SIZE: (u32, u32) = (800, 600);

    pub fn new(title: impl Into<String>) -> Window {
        Window {
            title: title.into(),
            size: Window::DEFAULT_SIZE,
            theme: Theme::Light,
            dropped: None,
        }
    }

    /// Scaffolding: makes the window write `window dropped` to `log` when it is dropped.
    pub fn record_drop(&mut self, log: Log) {
        self.dropped = Some(log);
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(log) = &self.dropped {
            log.push("window dropped");
        }
    }
}

/// Emitted after the size of a window changed.
pub enum Resized {}

impl EventMut for Resized {
    type Parent = Window;
    type Args<'a> = ResizedArgs;
}

#[non_exhaustive]
pub struct ResizedArgs {
    pub from: (u32, u32),
}

/// Emitted while a window renders.
pub enum Render {}

impl Event for Render {
    type Parent = Window;
    type Args<'a> = RenderArgs<'a>;
}

#[non_exhaustive]
pub struct RenderArgs<'a> {
    pub out: &'a mut String,
}

/// Creates a window together with whatever the registered mods attach to windows.
pub fn open_window(cx: Cx<'_>, title: &str) -> Scope<Window> {
    cx.create(Window::new(title))
}

/// As [`open_window`], where a mod of windows may fail.
pub fn try_open_window(cx: Cx<'_>, title: &str) -> Result<Scope<Window>, di::Error> {
    cx.try_create(Window::new(title))
}

/// As [`try_open_window`], where a mod of windows may be async.
pub async fn open_window_async(cx: Cx<'_>, title: &str) -> Result<Scope<Window>, di::Error> {
    cx.create_async(Window::new(title)).await
}

pub trait WindowOps {
    fn resize(&mut self, cx: Cx<'_>, width: u32, height: u32);

    fn render(&self, cx: Cx<'_>) -> String;
}

impl WindowOps for Scope<Window> {
    fn resize(&mut self, cx: Cx<'_>, width: u32, height: u32) {
        let mut resized = ResizedArgs { from: self.size };
        self.size = (width, height);
        cx.emit_mut::<Resized>(self, &mut resized);
    }

    fn render(&self, cx: Cx<'_>) -> String {
        let theme = match self.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let mut out = String::new();
        let (width, height) = self.size;
        let _ = write!(out, "{} {width}x{height} {theme}", self.title);
        cx.emit::<Render>(self, &mut RenderArgs { out: &mut out });
        out
    }
}

/// Scaffolding: a list of lines that values append to and the app reads.
#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    pub fn push(&self, line: impl Into<String>) {
        self.lines().push(line.into());
    }

    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.lines())
    }

    fn lines(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
