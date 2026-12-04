//! The base crate of the editor scenario: it defines [`Window`] and knows no mod.
//!
//! What a core crate writes for the static `di`:
//!
//! - the parent type, and its registration: [`register`] declares `Window` as a parent type;
//! - a trait for the children of the parent ([`WindowMod`]: hooks with empty defaults), forwarded
//!   through the list of children (`()` and pairs);
//! - the behaviour that mods change ([`OpenWindow`]: `resize`, `render`), implemented for
//!   `Scope<Window, K>` and therefore invoked on the window-with-mods, not on `Window`;
//! - functions that create the parent through whatever registry the app composed ([`open`],
//!   [`open_window`]). They are generic over the registry `C` and the index parameter `I`, which
//!   the caller never writes; their return type names the children as `C::Children`.
//!
//! Code that only uses an open window needs one parameter (`&mut Scope<Window, K>` with
//! `K: WindowMod`, or `&mut impl OpenWindow`) or none (`&mut dyn OpenWindow`).

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;

use di::{Create, Parent, Scope};

/// Lines appended in the order things happen. The logger's sink, and test scaffolding: the drop
/// recorder of the window, the status bar and the clock.
pub type Sink = Rc<RefCell<Vec<String>>>;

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
    drop_log: Option<Sink>,
}

impl Window {
    /// A light window of 800x600.
    pub fn new(title: &str) -> Self {
        Window { title: title.to_string(), size: (800, 600), theme: Theme::Light, drop_log: None }
    }

    /// Test scaffolding: the window writes "window" into `sink` when it is dropped.
    pub fn record_drop(mut self, sink: &Sink) -> Self {
        self.drop_log = Some(sink.clone());
        self
    }

    /// The window's own part of the rendering; children append theirs.
    pub fn render_frame(&self, out: &mut String) {
        let theme = match self.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let _ = write!(out, "{} {}x{} {theme}", self.title, self.size.0, self.size.1);
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(sink) = &self.drop_log {
            sink.borrow_mut().push("window".to_string());
        }
    }
}

/// What a child attached to a [`Window`] may hook. Every method defaults to doing nothing.
///
/// A hook gets its own state as `self` and the window next to it, so a stateful mod needs neither
/// `Rc` nor `RefCell`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is attached to a `Window` but does not implement `WindowMod`",
    label = "a child of `Window` that is not a `WindowMod`",
    note = "every value a mod attaches to a `Window` implements `core::WindowMod`; `impl WindowMod for {Self} {{}}` hooks nothing"
)]
pub trait WindowMod {
    /// Called after the window's size changed.
    fn resized(&mut self, _window: &mut Window) {}

    /// Appends this child's part of the rendering.
    fn render(&self, _window: &Window, _out: &mut String) {}
}

/// The child of a mod that only patches, and the end of the list of children.
impl WindowMod for () {}

/// The list of children: hooks run in the order the children were attached.
impl<Last: WindowMod, Earlier: WindowMod> WindowMod for (Last, Earlier) {
    fn resized(&mut self, window: &mut Window) {
        self.1.resized(window);
        self.0.resized(window);
    }

    fn render(&self, window: &Window, out: &mut String) {
        self.1.render(window, out);
        self.0.render(window, out);
    }
}

/// The child of a mod registered as `Option<M>`.
impl<T: WindowMod> WindowMod for Option<T> {
    fn resized(&mut self, window: &mut Window) {
        if let Some(child) = self {
            child.resized(window);
        }
    }

    fn render(&self, window: &Window, out: &mut String) {
        if let Some(child) = self {
            child.render(window, out);
        }
    }
}

/// The behaviour of a window that has its mods: implemented for every `Scope<Window, K>`.
pub trait OpenWindow {
    /// Sets the size and tells the children.
    fn resize(&mut self, width: u32, height: u32);

    /// The window's frame followed by what each child adds.
    fn render(&self) -> String;
}

impl<K: WindowMod> OpenWindow for Scope<Window, K> {
    fn resize(&mut self, width: u32, height: u32) {
        let (window, children) = self.parts_mut();
        window.size = (width, height);
        children.resized(window);
    }

    fn render(&self) -> String {
        let (window, children) = self.parts();
        let mut out = String::new();
        window.render_frame(&mut out);
        children.render(window, &mut out);
        out
    }
}

/// This crate's registration: declares [`Window`] as a parent type. It registers no mod.
pub fn register() -> Parent<Window> {
    di::parent()
}

/// Gives `window` the mods registered for `Window` in `cx`.
pub fn open<C, I>(cx: &C, window: Window) -> Scope<Window, C::Children>
where
    C: Create<Window, I>,
    C::Children: WindowMod,
{
    cx.create(window)
}

/// Creates a window with its mods.
pub fn open_window<C, I>(cx: &C, title: &str) -> Scope<Window, C::Children>
where
    C: Create<Window, I>,
    C::Children: WindowMod,
{
    open(cx, Window::new(title))
}
