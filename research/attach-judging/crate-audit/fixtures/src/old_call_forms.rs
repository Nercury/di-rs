//! The call forms of research/attach against the crate: the functions of a scope called as
//! methods, and an emit on the scope. Control: the forms of the crate. What matters is what the
//! compiler tells somebody who writes the old form.

use di::{Cx, Event, Scope};

pub struct Doc(pub u64);
pub enum Saved {}
impl Event for Saved {
    type Parent = Doc;
    type Args<'a> = u32;
}

#[cfg(not(feature = "old_call_forms"))]
pub fn use_it(cx: Cx<'_>, doc: &Scope<Doc>) -> usize {
    cx.emit::<Saved>(doc, &mut 0);
    Scope::child_count(doc) + usize::from(Scope::child::<u8>(doc).is_some())
}

#[cfg(feature = "old_call_forms")]
pub fn use_it(cx: Cx<'_>, doc: &Scope<Doc>) -> usize {
    doc.emit::<Saved>(cx, &mut 0);
    doc.child_count() + usize::from(doc.child::<u8>().is_some())
}
