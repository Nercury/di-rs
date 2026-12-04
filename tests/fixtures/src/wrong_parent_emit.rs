//! An event can only be emitted on a scope of its parent type. Control: an event of `Window` on
//! the scope of a window. Rejected: the same event on the scope of a panel.

use di::{Cx, Event, Scope};
use editor_core::Window;

pub struct Panel {
    pub lines: u32,
}

pub enum Blink {}

impl Event for Blink {
    type Parent = Window;
    type Args<'a> = ();
}

#[cfg(not(feature = "wrong_parent_emit"))]
pub fn blink(cx: Cx<'_>, window: &Scope<Window>, _panel: &Scope<Panel>) {
    cx.emit::<Blink>(window, &mut ());
}

#[cfg(feature = "wrong_parent_emit")]
pub fn blink(cx: Cx<'_>, _window: &Scope<Window>, panel: &Scope<Panel>) {
    cx.emit::<Blink>(panel, &mut ());
}
