//! judge probe: the context argument. In the design under test a scope holds no pointer to its
//! registry, so every behaviour call and every hook takes a `Cx`. This crate shows where that is
//! a burden and what the alternative, a handle that carries the context, costs.
//!
//! - [`Bound`]: such a handle, written by an app on top of the unchanged `di`: 26 lines, and 13
//!   more to forward core's two window behaviours. Behaviour calls on it take no context. It has
//!   a lifetime, is 16 bytes larger, and cannot ride along as a child (feature `bound_as_child`
//!   shows the compiler's answer).
//! - [`callbacks`]: callbacks that must be `'static` (an event loop, a timer). A `Cx` borrows the
//!   registry, so the app either leaks the registry or shares it in an `Rc` and takes a fresh
//!   context in every callback.
//! - [`Shown`]: a trait with a fixed signature (`Display`) needs an adapter that carries the
//!   context.
//! - [`owning::App`]: an app type that owns the registry and its windows side by side and hides
//!   the context from its callers. That works because a scope has no lifetime.
#![forbid(unsafe_code)]

use std::fmt;
use std::ops::{Deref, DerefMut};

use di::{Cx, Event, EventMut, Scope};
use editor_core::{Window, WindowOps};

pub mod callbacks;
pub mod owning;

/// A scope together with the context it was created through.
pub struct Bound<'r, P> {
    scope: Scope<P>,
    cx: Cx<'r>,
}

impl<'r, P: 'static> Bound<'r, P> {
    pub fn create(cx: Cx<'r>, parent: P) -> Bound<'r, P> {
        Bound { scope: cx.create(parent), cx }
    }

    pub fn emit<E: Event<Parent = P>>(&self, args: &mut E::Args<'_>) {
        self.scope.emit::<E>(self.cx, args);
    }

    pub fn emit_mut<E: EventMut<Parent = P>>(&mut self, args: &mut E::Args<'_>) {
        self.scope.emit_mut::<E>(self.cx, args);
    }
}

impl<P> Deref for Bound<'_, P> {
    type Target = Scope<P>;

    fn deref(&self) -> &Scope<P> {
        &self.scope
    }
}

impl<P> DerefMut for Bound<'_, P> {
    fn deref_mut(&mut self) -> &mut Scope<P> {
        &mut self.scope
    }
}

/// Core's window behaviour without the context argument.
pub trait BoundWindowOps {
    fn resize(&mut self, width: u32, height: u32);
    fn render(&self) -> String;
}

impl BoundWindowOps for Bound<'_, Window> {
    fn resize(&mut self, width: u32, height: u32) {
        let cx = self.cx;
        WindowOps::resize(&mut self.scope, cx, width, height);
    }

    fn render(&self) -> String {
        WindowOps::render(&self.scope, self.cx)
    }
}

/// `{}` for a window with its mods: `Display::fmt` has no context, so the adapter carries it.
pub struct Shown<'a>(pub &'a Scope<Window>, pub Cx<'a>);

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.render(self.1))
    }
}

/// A value that is a parent with behaviour of its own cannot ride along as a `Bound`: a
/// constructor gets its context for the length of the call, and a child is `'static`. Control:
/// the child is the bare scope and the hook passes the context it is given.
pub struct Gutter {
    pub width: u32,
}

pub enum Widen {}

impl EventMut for Widen {
    type Parent = Gutter;
    type Args<'a> = u32;
}

pub fn register_gutter(builder: &mut di::Builder) {
    #[cfg(not(feature = "bound_as_child"))]
    builder
        .attach(|cx, _: &mut Window| cx.create(Gutter { width: 2 }))
        .on_mut::<editor_core::Resized>(|cx, _, gutter, _| gutter.emit_mut::<Widen>(cx, &mut 1));
    #[cfg(feature = "bound_as_child")]
    builder
        .attach(|cx, _: &mut Window| Bound::create(cx, Gutter { width: 2 }))
        .on_mut::<editor_core::Resized>(|_, _, gutter, _| gutter.emit_mut::<Widen>(&mut 1));
}
