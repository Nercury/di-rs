//! The emitting side of `wrong_event_kind`: `Cx::emit` takes shared events and `Cx::emit_mut`
//! exclusive ones, and the compiler names the method that the other kind needs. `Moved` is an
//! exclusive event of `Cursor`, `Drawn` a shared one. Control: each event is emitted with the
//! method of its kind. Rejected: the two methods swapped.

use di::{Cx, Event, EventMut, Scope};

pub struct Cursor {
    pub column: u32,
}

pub enum Moved {}

impl EventMut for Moved {
    type Parent = Cursor;
    type Args<'a> = u32;
}

pub enum Drawn {}

impl Event for Drawn {
    type Parent = Cursor;
    type Args<'a> = String;
}

pub fn move_and_draw(cx: Cx<'_>, cursor: &mut Scope<Cursor>) -> String {
    let mut out = String::new();
    #[cfg(not(feature = "wrong_event_kind_emit"))]
    {
        cx.emit_mut::<Moved>(cursor, &mut 1);
        cx.emit::<Drawn>(cursor, &mut out);
    }
    #[cfg(feature = "wrong_event_kind_emit")]
    {
        cx.emit::<Moved>(cursor, &mut 1);
        cx.emit_mut::<Drawn>(cursor, &mut out);
    }
    out
}
