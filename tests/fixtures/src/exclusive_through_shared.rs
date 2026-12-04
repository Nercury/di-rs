//! An exclusive event lends `&mut` to the parent and to the children, so emitting it needs
//! `&mut Scope`; a shared event is emitted through `&Scope`. `Scrolled` is an exclusive event of
//! `Panel`, `Paint` a shared one. Control: the shared event through a shared reference.
//! Rejected: the exclusive event through it as well.

use di::{Cx, Event, EventMut, Scope};

pub struct Panel {
    pub lines: u32,
}

pub enum Scrolled {}

impl EventMut for Scrolled {
    type Parent = Panel;
    type Args<'a> = u32;
}

pub enum Paint {}

impl Event for Paint {
    type Parent = Panel;
    type Args<'a> = String;
}

#[cfg(not(feature = "exclusive_through_shared"))]
pub fn show(cx: Cx<'_>, panel: &Scope<Panel>) -> String {
    let mut out = String::new();
    cx.emit::<Paint>(panel, &mut out);
    out
}

#[cfg(feature = "exclusive_through_shared")]
pub fn show(cx: Cx<'_>, panel: &Scope<Panel>) -> String {
    let mut out = String::new();
    cx.emit_mut::<Scrolled>(panel, &mut 1);
    cx.emit::<Paint>(panel, &mut out);
    out
}
