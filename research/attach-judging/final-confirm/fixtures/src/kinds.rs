//! `Scrolled` is an exclusive event of `Panel`, `Paint` a shared one.

use di::{Builder, Cx, Event, EventMut, Scope};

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

/// The emitting side. Control: each event with the method of its kind. Under test: swapped.
pub fn scroll_and_paint(panel: &mut Scope<Panel>, cx: Cx<'_>) -> String {
    let mut by = 1;
    let mut out = String::new();
    #[cfg(not(feature = "emit_wrong_kind"))]
    {
        panel.emit_mut::<Scrolled>(cx, &mut by);
        panel.emit::<Paint>(cx, &mut out);
    }
    #[cfg(feature = "emit_wrong_kind")]
    {
        panel.emit::<Scrolled>(cx, &mut by);
        panel.emit_mut::<Paint>(cx, &mut out);
    }
    out
}

/// A hook without a child, registered on the builder. Control: the method of the event's kind.
pub fn register_bare(builder: &mut Builder) {
    #[cfg(not(feature = "bare_hook_wrong_kind"))]
    builder.on_mut::<Scrolled>(|_, _, _| ());
    #[cfg(feature = "bare_hook_wrong_kind")]
    builder.on::<Scrolled>(|_, _, _| ());
}

/// A type that is no event at all, a slip of the name. Control: the event.
pub fn register_typo(builder: &mut Builder) {
    #[cfg(not(feature = "not_an_event"))]
    builder.on::<Paint>(|_, _, _| ());
    #[cfg(feature = "not_an_event")]
    builder.on::<Panel>(|_, _, _| ());
}
