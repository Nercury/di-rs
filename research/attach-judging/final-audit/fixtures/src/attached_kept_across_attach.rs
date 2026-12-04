//! Control: the first mod registers its hook, then the second mod is attached.
//! Rejected: the second mod is attached while the handle of the first is still to be used.

use di::Builder;
use editor_core::{Resized, Window};

pub struct First(u32);
pub struct Second(u32);

#[cfg(not(feature = "attached_kept_across_attach"))]
pub fn register(builder: &mut Builder) {
    let first = builder.attach(|_, _: &mut Window| First(0));
    first.on_mut::<Resized>(|_, _, first, _| first.0 += 1);
    builder.attach(|_, _: &mut Window| Second(0)).on_mut::<Resized>(|_, _, second, _| second.0 += 1);
}

#[cfg(feature = "attached_kept_across_attach")]
pub fn register(builder: &mut Builder) {
    let first = builder.attach(|_, _: &mut Window| First(0));
    builder.attach(|_, _: &mut Window| Second(0)).on_mut::<Resized>(|_, _, second, _| second.0 += 1);
    first.on_mut::<Resized>(|_, _, first, _| first.0 += 1);
}
