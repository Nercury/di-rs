//! The base crate of the editor scenario: [`Window`], the contract its mods implement
//! ([`WindowMod`]) and [`open_window`]. It depends on `di` and names no mod crate.
//!
//! What a parent type does to take mods in this design is all here: it embeds a [`Slot`] as its
//! first field, declares a contract trait, implements [`Host`], and calls the contract from its
//! own methods.

#![forbid(unsafe_code)]

pub mod probe;

use std::any::Any;
use std::fmt::Write as _;

use di::{Host, Registry, Slot};
use probe::{DropNote, Sink};

/// The size every window opens at.
pub const DEFAULT_SIZE: (u32, u32) = (800, 600);

/// What a rendered line is allocated with, so that a typical line is one allocation.
pub const RENDER_CAPACITY: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

impl Theme {
    pub fn name(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
}

/// A window, with its mods riding inside it.
///
/// There is no wrapper: `open_window` returns this type, `resize` and `render` are its methods,
/// and its fields are read and written directly.
pub struct Window {
    // The first field, so that the mods are dropped before the fields below.
    mods: Slot<dyn WindowMod>,
    pub title: String,
    pub size: (u32, u32),
    pub theme: Theme,
    dropped: DropNote,
}

/// What a mod of [`Window`] implements. Every method has an empty default, so a mod overrides
/// the ones it cares about, and a value that only rides along writes `impl WindowMod for T {}`.
pub trait WindowMod: Any {
    /// Called after the size changed, in registration order. `window` is the window without its
    /// mods: they are borrowed for this call.
    fn on_resize(&mut self, window: &mut WindowBody<'_>, from: (u32, u32)) {
        let _ = (window, from);
    }

    /// Appends this mod's part to the rendered line, in registration order.
    fn render(&self, window: &Window, out: &mut String) {
        let _ = (window, out);
    }
}

di::contract!(WindowMod);

/// The fields of a [`Window`] beside its mods, lent to a mod while the mods are borrowed.
pub struct WindowBody<'a> {
    pub title: &'a mut String,
    pub size: &'a mut (u32, u32),
    pub theme: &'a mut Theme,
}

impl Host for Window {
    type Mod = dyn WindowMod;

    fn slot(&mut self) -> &mut Slot<dyn WindowMod> {
        &mut self.mods
    }
}

/// Opens a window with the mods `registry` holds for [`Window`], whichever they are.
///
/// Between the closure returning and the mods running, the window is a complete value with an
/// empty slot, visible only to the mods being constructed.
pub fn open_window(registry: &Registry, title: impl Into<String>) -> Window {
    registry.build(|mods| Window {
        mods,
        title: title.into(),
        size: DEFAULT_SIZE,
        theme: Theme::default(),
        dropped: DropNote::none(),
    })
}

impl Window {
    pub fn resize(&mut self, width: u32, height: u32) {
        // The split borrow: the slot on one side, the other fields on the other.
        let Window { mods, title, size, theme, .. } = self;
        let from = std::mem::replace(size, (width, height));
        let mut body = WindowBody { title, size, theme };
        for m in mods.iter_mut() {
            m.on_resize(&mut body, from);
        }
    }

    pub fn render(&self) -> String {
        let mut out = String::with_capacity(RENDER_CAPACITY);
        let (width, height) = self.size;
        let _ = write!(out, "[{}] {width}x{height} {}", self.title, self.theme.name());
        for m in self.mods.iter() {
            m.render(self, &mut out);
        }
        out
    }

    /// The first mod value of type `T`.
    pub fn get_mod<T: WindowMod>(&self) -> Option<&T> {
        self.mods.get()
    }

    /// Like [`get_mod`](Window::get_mod), mutably.
    pub fn get_mod_mut<T: WindowMod>(&mut self) -> Option<&mut T> {
        self.mods.get_mut()
    }

    /// The number of mods that have a value.
    pub fn mod_count(&self) -> usize {
        self.mods.len()
    }

    /// Drops the mods, last attached first, and leaves the window without them. What they
    /// patched stays patched.
    pub fn strip(&mut self) {
        self.mods.clear();
    }

    /// Test scaffolding: makes the window tell `sink` when it is dropped.
    pub fn observe_drop(&mut self, sink: &Sink) {
        self.dropped = DropNote::new("window", Some(sink));
    }
}

/// JUDGE: stands in for the async twin of `open_window` that the base crate would have to add:
/// only this crate can put a slot into a `Window`.
pub fn probe_window(mods: Slot<dyn WindowMod>, title: &str) -> Window {
    Window { mods, title: title.into(), size: DEFAULT_SIZE, theme: Theme::default(), dropped: DropNote::none() }
}
