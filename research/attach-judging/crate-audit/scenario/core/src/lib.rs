//! The base crate of the editor scenario: `research/attach/core/src/lib.rs`, ported to the `di`
//! crate at the repository root. Two things changed and nothing else:
//!
//! - the two emits go through the context (`cx.emit_mut::<Resized>(self, ..)`,
//!   `cx.emit::<Render>(self, ..)`) instead of through the scope;
//! - [`Log`], the test sink, is `Arc<Mutex<..>>` instead of `Rc<RefCell<..>>`, because the
//!   registrations of the mods capture it and what a registered closure captures has to be
//!   `Send + Sync`. An `Option<Log>` is 8 bytes either way, so every size of the scenario is
//!   what it was.

#![forbid(unsafe_code)]

use std::fmt::Write;
use std::sync::{Arc, Mutex, PoisonError};

use di::{Cx, Event, EventMut, Scope};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

pub struct Window {
    pub title: String,
    pub size: (u32, u32),
    pub theme: Theme,
    /// Test scaffolding, see [`Window::record_drop`].
    dropped: Option<Log>,
}

impl Window {
    pub const DEFAULT_SIZE: (u32, u32) = (800, 600);

    /// A light window at the default size.
    pub fn new(title: impl Into<String>) -> Window {
        Window { title: title.into(), size: Window::DEFAULT_SIZE, theme: Theme::Light, dropped: None }
    }

    /// Test scaffolding: makes the window write `window dropped` to `log` when it is dropped.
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

/// Emitted after the size of a window changed. Hooks may change the window and their own child.
pub enum Resized {}

impl EventMut for Resized {
    type Parent = Window;
    type Args<'a> = ResizedArgs;
}

#[non_exhaustive]
pub struct ResizedArgs {
    pub from: (u32, u32),
    pub to: (u32, u32),
}

/// Emitted while a window renders, after the window wrote its own part. Hooks append theirs.
pub enum Render {}

impl Event for Render {
    type Parent = Window;
    type Args<'a> = RenderArgs<'a>;
}

#[non_exhaustive]
pub struct RenderArgs<'a> {
    /// The rendering so far, lent by whoever renders.
    pub out: &'a mut String,
}

/// Creates a window titled `title` together with whatever the registered mods attach to windows.
pub fn open_window(cx: Cx<'_>, title: &str) -> Scope<Window> {
    cx.create(Window::new(title))
}

/// The window behaviour that mods take part in.
pub trait WindowOps {
    fn resize(&mut self, cx: Cx<'_>, width: u32, height: u32);

    fn render(&self, cx: Cx<'_>) -> String;

    /// Appends `<title> <width>x<height> <theme>` and whatever the mods add.
    fn render_into(&self, cx: Cx<'_>, out: &mut String);
}

impl WindowOps for Scope<Window> {
    fn resize(&mut self, cx: Cx<'_>, width: u32, height: u32) {
        let mut resized = ResizedArgs { from: self.size, to: (width, height) };
        self.size = resized.to;
        cx.emit_mut::<Resized>(self, &mut resized);
    }

    fn render(&self, cx: Cx<'_>) -> String {
        let mut out = String::with_capacity(64);
        self.render_into(cx, &mut out);
        out
    }

    fn render_into(&self, cx: Cx<'_>, out: &mut String) {
        let theme = match self.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let _ = write!(out, "{} {}x{} {theme}", self.title, self.size.0, self.size.1);
        cx.emit::<Render>(self, &mut RenderArgs { out });
    }
}

/// Test scaffolding shared by the scenario crates: a list of lines that values append to and the
/// app reads. It is the sink of the logger and the recorder of drops. `Send + Sync`, because the
/// registered constructors capture it.
#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    pub fn new() -> Log {
        Log::default()
    }

    pub fn push(&self, line: impl Into<String>) {
        self.lines().push(line.into());
    }

    /// Removes and returns the lines written so far.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.lines())
    }

    fn lines(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
