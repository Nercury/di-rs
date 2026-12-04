//! `di` hands a hook the parent and its own child, never the scope. An emitter can lend the
//! scope all the same, in the arguments of a shared event: `&Scope` is free to be lent twice.
//! An exclusive event cannot lend the scope it is emitted on, because `emit_mut` borrows that
//! scope exclusively for as long as its hooks run. `Inspect` is a shared event of `Canvas`
//! whose arguments are a scope of a canvas, `Repaint` an exclusive one. Control: the shared
//! event is emitted on a scope with that same scope as its arguments. Rejected: the exclusive
//! event as well.

use di::{Cx, Event, EventMut, Scope};

pub struct Canvas {
    pub strokes: u32,
}

pub enum Inspect {}

impl Event for Inspect {
    type Parent = Canvas;
    type Args<'a> = &'a Scope<Canvas>;
}

pub enum Repaint {}

impl EventMut for Repaint {
    type Parent = Canvas;
    type Args<'a> = &'a Scope<Canvas>;
}

#[cfg(not(feature = "exclusive_lends_scope"))]
pub fn show(cx: Cx<'_>, mut canvas: Scope<Canvas>) -> Scope<Canvas> {
    cx.emit::<Inspect>(&canvas, &mut &canvas);
    canvas.strokes += 1;
    canvas
}

#[cfg(feature = "exclusive_lends_scope")]
pub fn show(cx: Cx<'_>, mut canvas: Scope<Canvas>) -> Scope<Canvas> {
    cx.emit::<Inspect>(&canvas, &mut &canvas);
    cx.emit_mut::<Repaint>(&mut canvas, &mut &canvas);
    canvas
}
