//! The mods of a parent are found by the `TypeId` of its type, so a parent type is `'static`: a
//! parent that borrows cannot be created through the registry. Borrowed data reaches mods through
//! the arguments of an event. Control: the parent owns its text. Rejected: it borrows it.

use di::{Cx, Scope};

#[cfg(not(feature = "borrowed_parent"))]
pub struct Line {
    pub text: String,
}

#[cfg(not(feature = "borrowed_parent"))]
pub fn open(cx: Cx<'_>, text: &str) -> Scope<Line> {
    cx.create(Line {
        text: text.to_string(),
    })
}

#[cfg(feature = "borrowed_parent")]
pub struct Line<'a> {
    pub text: &'a str,
}

#[cfg(feature = "borrowed_parent")]
pub fn open<'a>(cx: Cx<'_>, text: &'a str) -> Scope<Line<'a>> {
    cx.create(Line { text })
}
