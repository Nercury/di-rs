//! The base crate of the editor scenario. It defines `Window` and knows no mod; it depends on
//! `di` alone.
//!
//! `Window` is plain data: a title, a size and a theme. It implements no trait of `di` and holds
//! no hook list or slot, so a window taken out of its scope has nothing of the mods left in it.
//! What this crate writes for `di` is on the scope side:
//!
//! - [`open_window`] creates the window through the registry, which runs whatever mods the app
//!   registered.
//! - The two points where mods take part in a window's behaviour are events: [`Resized`], whose
//!   hooks may change the window and their own state, and [`Render`], whose hooks only read and
//!   append to the output that the arguments lend them. That choice binds every mod: rendering
//!   works through `&Scope<Window>`, and in return a mod that changes state of its own while a
//!   window renders has to keep that state in a `Cell`. The logger is a plain struct because it
//!   counts in `Resized` and only reads in `Render`.
//! - Resizing and rendering are the extension trait [`WindowOps`] on `Scope<Window>`: each
//!   method does the window's own part and emits the event. A bare `Window` cannot be resized or
//!   rendered with the mods taking part, because their state lives in the scope.
//!
//! The arguments of both events are `non_exhaustive`: other crates read and write their fields,
//! but only this crate can construct them, so every emit of these events starts here, after the
//! window's own part. It does not keep a hook from passing the arguments it was lent on to
//! another window's scope, which runs the hooks of that window without the window's own part.
//!
//! `Window` has no `resize` or `render` method of its own. One would be reached through the
//! scope's `Deref` wherever `WindowOps` is not imported, and would run without the mods. A write
//! to `size` through the scope is possible as well and emits nothing.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;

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

/// Emitted after a window's size changed. Hooks may change the window and their own child.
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
        self.emit_mut::<Resized>(cx, &mut resized);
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
        self.emit::<Render>(cx, &mut RenderArgs { out });
    }
}

/// Test scaffolding shared by the scenario crates: a list of lines that values append to and the
/// app reads. It is the logger's sink and the recorder of drops. It has to outlive the windows
/// it reports on, so it is the one shared value of the scenario.
#[derive(Clone, Default)]
pub struct Log(Rc<RefCell<Vec<String>>>);

impl Log {
    pub fn new() -> Log {
        Log::default()
    }

    pub fn push(&self, line: impl Into<String>) {
        self.0.borrow_mut().push(line.into());
    }

    /// Removes and returns the lines written so far.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.borrow_mut())
    }
}
