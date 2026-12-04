//! The arguments of the events that core defines are `non_exhaustive`, so only core can construct
//! them and only core can emit those events. Control: an event of this crate for the same parent
//! type, which this crate emits. Rejected: this crate emits the `Render` of core.

use di::{Cx, Event, Scope};
use editor_core::Window;

pub enum Own {}

impl Event for Own {
    type Parent = Window;
    type Args<'a> = OwnArgs<'a>;
}

pub struct OwnArgs<'a> {
    pub out: &'a mut String,
}

#[cfg(not(feature = "foreign_emit"))]
pub fn emit(window: &Scope<Window>, cx: Cx<'_>, out: &mut String) {
    window.emit::<Own>(cx, &mut OwnArgs { out });
}

#[cfg(feature = "foreign_emit")]
pub fn emit(window: &Scope<Window>, cx: Cx<'_>, out: &mut String) {
    window.emit::<editor_core::Render>(cx, &mut editor_core::RenderArgs { out });
}
