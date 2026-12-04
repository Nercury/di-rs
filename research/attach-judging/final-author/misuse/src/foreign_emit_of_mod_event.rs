//! Another crate emits the patch point of `mod-autosave` itself. The arguments are
//! `non_exhaustive`, the convention core uses, so only the crate that owns the event can emit it.
//! Control: the crate emits an event of its own on the same scope.

use di::{Cx, Event, Scope};
use mod_autosave::{Autosave, Flushed, FlushedArgs};

pub enum Poked {}

impl Event for Poked {
    type Parent = Autosave;
    type Args<'a> = ();
}

pub fn poke(autosave: &Scope<Autosave>, cx: Cx<'_>) {
    #[cfg(not(feature = "foreign_emit_of_mod_event"))]
    autosave.emit::<Poked>(cx, &mut ());
    #[cfg(feature = "foreign_emit_of_mod_event")]
    autosave.emit::<Flushed>(cx, &mut FlushedArgs);
}
