//! A base crate as the fixtures need one: a parent type, an exclusive and a shared event of it,
//! and the behaviour that emits them.
//!
//! The arguments of both events are `non_exhaustive`: other crates read and write their fields,
//! but only this crate can construct them, so every emit of these events starts here.

#![forbid(unsafe_code)]

use di::{Cx, Event, EventMut, Scope};

pub struct Window {
    pub title: String,
    pub size: (u32, u32),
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

pub fn resize(window: &mut Scope<Window>, cx: Cx<'_>, width: u32, height: u32) {
    let mut resized = ResizedArgs {
        from: window.size,
        to: (width, height),
    };
    window.size = resized.to;
    cx.emit_mut::<Resized>(window, &mut resized);
}

pub fn render(window: &Scope<Window>, cx: Cx<'_>) -> String {
    let mut out = format!("{} {}x{}", window.title, window.size.0, window.size.1);
    cx.emit::<Render>(window, &mut RenderArgs { out: &mut out });
    out
}
