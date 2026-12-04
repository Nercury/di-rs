//! The base crate of the editor scenario: `Window` and the patch points mods use. It depends on
//! `di` and on no mod.
//!
//! The crate is named after its role in the scenario. Crates that depend on it see it as `core`,
//! so they reach the standard library's `core` through `std`.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;

use di::{Cx, Scope};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

type ResizeHook = Box<dyn FnMut(u32, u32)>;
type RenderHook = Box<dyn Fn(&mut String)>;

/// A window. Mods change how it resizes and renders through its two hook lists, and its plain
/// fields directly.
pub struct Window {
    pub title: String,
    pub size: (u32, u32),
    pub theme: Theme,
    resize_hooks: Vec<ResizeHook>,
    render_hooks: Vec<RenderHook>,
    /// Test scaffolding, see [`Window::log_drop`].
    drop_log: Option<Log>,
}

impl Window {
    /// A light 800x600 window without hooks.
    pub fn new(title: &str) -> Window {
        Window {
            title: title.to_string(),
            size: (800, 600),
            theme: Theme::Light,
            resize_hooks: Vec::new(),
            render_hooks: Vec::new(),
            drop_log: None,
        }
    }

    /// Calls `hook` with the new size after every resize, after the hooks added before it.
    pub fn on_resize(&mut self, hook: impl FnMut(u32, u32) + 'static) {
        self.resize_hooks.push(Box::new(hook));
    }

    /// Lets `hook` append one part to every rendering, after the parts of the hooks added before it.
    pub fn on_render(&mut self, hook: impl Fn(&mut String) + 'static) {
        self.render_hooks.push(Box::new(hook));
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        for hook in &mut self.resize_hooks {
            hook(width, height);
        }
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        self.render_into(&mut out);
        out
    }

    /// Appends `<title> <width>x<height> <theme>` and one space-separated part per render hook.
    pub fn render_into(&self, out: &mut String) {
        let theme = match self.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let _ = write!(out, "{} {}x{} {theme}", self.title, self.size.0, self.size.1);
        for hook in &self.render_hooks {
            let before = out.len();
            out.push(' ');
            hook(out);
            if out.len() == before + 1 {
                // The hook had nothing to show.
                out.truncate(before);
            }
        }
    }

    /// Test scaffolding: writes `window dropped` to `log` when this window is dropped.
    pub fn log_drop(&mut self, log: Log) {
        self.drop_log = Some(log);
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(log) = &self.drop_log {
            log.push("window dropped");
        }
    }
}

/// Creates a window titled `title` together with whatever the registered mods attach to windows.
pub fn open_window(cx: Cx<'_>, title: &str) -> Scope<Window> {
    cx.create(Window::new(title))
}

/// Test scaffolding shared by the scenario crates: a list of lines that values append to, used as
/// the logger's sink and to record the order of drops.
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
