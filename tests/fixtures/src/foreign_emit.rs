//! The arguments of the events that `editor-core` defines are `non_exhaustive`, so only that
//! crate can construct them and only that crate can emit those events. Control: an event of
//! this crate for the same parent type, which this crate emits. Rejected: this crate emits the
//! `Render` of `editor-core`.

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
pub fn emit(cx: Cx<'_>, window: &Scope<Window>, out: &mut String) {
    cx.emit::<Own>(window, &mut OwnArgs { out });
}

#[cfg(feature = "foreign_emit")]
pub fn emit(cx: Cx<'_>, window: &Scope<Window>, out: &mut String) {
    cx.emit::<editor_core::Render>(window, &mut editor_core::RenderArgs { out });
}
