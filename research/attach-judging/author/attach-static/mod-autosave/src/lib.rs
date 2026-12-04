//! judge probe: a stateful mod of `Window` that is itself a parent (static).
#![forbid(unsafe_code)]

use std::cell::Cell;

pub use core::Sink;
use core::{Window, WindowMod};
use di::{Attach, Create, Mod, Parent, Scope};

pub struct Autosave {
    /// Shown in the window's rendering. Mods of `Autosave` may change it.
    pub label: String,
    // `WindowMod::render` takes `&self`, so what a render changes sits in cells.
    renders: Cell<u32>,
    dirty: Cell<bool>,
    sink: Option<Sink>,
}

impl Autosave {
    fn new(sink: Option<Sink>) -> Self {
        Autosave { label: "autosave".to_string(), renders: Cell::new(0), dirty: Cell::new(false), sink }
    }

    pub fn renders(&self) -> u32 {
        self.renders.get()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.get()
    }
}

impl Drop for Autosave {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("autosave: closed after {} renders", self.renders.get()));
        }
    }
}

/// What a child attached to an [`Autosave`] may hook.
pub trait AutosaveMod {
    /// Called when a render finds the window dirty. `&self`, because the window renders through
    /// `&self`.
    fn flushed(&self) {}
}

impl AutosaveMod for () {}

impl<Last: AutosaveMod, Earlier: AutosaveMod> AutosaveMod for (Last, Earlier) {
    fn flushed(&self) {
        self.1.flushed();
        self.0.flushed();
    }
}

impl<T: AutosaveMod> AutosaveMod for Option<T> {
    fn flushed(&self) {
        if let Some(child) = self {
            child.flushed();
        }
    }
}

/// The mod of [`Window`]: creates an [`Autosave`] through the registry and attaches it.
pub struct AttachAutosave {
    sink: Option<Sink>,
}

/// The value riding along with a window: the autosave with the children of its own mods.
pub struct Attached<K>(pub Scope<Autosave, K>);

impl<C, I> Mod<Window, C, I> for AttachAutosave
where
    C: Create<Autosave, I>,
{
    type Child = Attached<C::Children>;

    fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
        Attached(cx.create(Autosave::new(self.sink.clone())))
    }
}

impl<K: AutosaveMod> WindowMod for Attached<K> {
    fn resized(&mut self, _window: &mut Window) {
        self.0.dirty.set(true);
    }

    fn render(&self, _window: &Window, out: &mut String) {
        let (autosave, children) = self.0.parts();
        out.push(' ');
        out.push_str(&autosave.label);
        if autosave.dirty.replace(false) {
            out.push_str(":dirty");
            children.flushed();
        } else {
            out.push_str(":clean");
        }
        autosave.renders.set(autosave.renders.get() + 1);
    }
}

/// This crate's registration: `Autosave` as a parent type, then the mod of `Window`.
pub fn register(sink: Option<Sink>) -> (Parent<Autosave>, Attach<Window, AttachAutosave>) {
    (di::parent(), di::attach(AttachAutosave { sink }))
}
