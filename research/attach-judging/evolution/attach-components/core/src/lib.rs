//! The base crate of the editor scenario. It defines `Window` and knows no mod.
//!
//! `Window` is a plain struct: no trait of `di` is implemented for it and it has no hook lists,
//! strategy fields or slots. What the crate writes for `di` is on the scope side:
//!
//! - [`open_window`] creates the window through the registry, which runs whatever mods the app
//!   registered;
//! - the behaviour that mods change, resizing and rendering, is the extension trait
//!   [`WindowOps`] on `Scope<Window>`. Each method does the window's own part and emits an event
//!   ([`Resized`], [`Render`]) that mods hook. A bare `Window` cannot be resized or rendered with
//!   its mods taking part, because their state lives in the scope.
//!
//! `Window` itself has no `resize` or `render` method. One with the same name would be reached
//! through the scope's `Deref` wherever `WindowOps` is not imported, and would run without the
//! mods. Writing `window.size` through the scope is possible too and emits nothing.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;

use di::{Registry, Scope};

/// Test scaffolding: an ordered record that values append to, shared with the app that reads it.
pub type Log = Rc<RefCell<Vec<String>>>;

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
    /// Test scaffolding: where the window records that it was dropped.
    dropped: Option<Log>,
}

impl Window {
    pub const DEFAULT_SIZE: (u32, u32) = (800, 600);

    pub fn new(title: impl Into<String>) -> Window {
        Window { title: title.into(), size: Window::DEFAULT_SIZE, theme: Theme::default(), dropped: None }
    }

    /// Test scaffolding: makes the window append "window" to `log` when it is dropped.
    pub fn record_drop(&mut self, log: Log) {
        self.dropped = Some(log);
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(log) = &self.dropped {
            log.borrow_mut().push("window".to_string());
        }
    }
}

/// Emitted after a window's size changed.
///
/// Like every event of this crate it is `non_exhaustive`: other crates can read it and hook it,
/// but only this crate can construct it, so only this crate can emit it.
#[non_exhaustive]
pub struct Resized {
    pub from: (u32, u32),
    pub to: (u32, u32),
}

/// Emitted while a window renders. Hooks append to `out`.
#[non_exhaustive]
pub struct Render {
    pub out: String,
}

/// Creates a window at the default size together with the mods registered for `Window`.
pub fn open_window(registry: &Registry, title: &str) -> Scope<Window> {
    registry.create(Window::new(title))
}

/// The window behaviour that mods take part in.
pub trait WindowOps {
    fn resize(&mut self, width: u32, height: u32);
    fn render(&mut self) -> String;
}

impl WindowOps for Scope<Window> {
    fn resize(&mut self, width: u32, height: u32) {
        let mut resized = Resized { from: self.size, to: (width, height) };
        self.size = resized.to;
        self.emit(&mut resized);
    }

    fn render(&mut self) -> String {
        let theme = match self.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let mut render = Render { out: String::with_capacity(64) };
        let _ = write!(render.out, "{} {}x{} {theme}", self.title, self.size.0, self.size.1);
        self.emit(&mut render);
        render.out
    }
}
