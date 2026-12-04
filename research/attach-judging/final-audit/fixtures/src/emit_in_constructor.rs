//! Control: the constructor reads the parent. Rejected: it emits an event of the parent type on
//! what it was given, which is the parent and not its scope.

use di::{Builder, Event};
use editor_core::Window;

pub enum Ping {}

impl Event for Ping {
    type Parent = Window;
    type Args<'a> = u32;
}

pub struct Seen(usize);

#[cfg(not(feature = "emit_in_constructor"))]
pub fn register(builder: &mut Builder) {
    builder.attach(|cx, window: &mut Window| Seen(window.title.len() + cx.depth() as usize));
}

#[cfg(feature = "emit_in_constructor")]
pub fn register(builder: &mut Builder) {
    builder.attach(|cx, window: &mut Window| {
        let mut heard = 0;
        window.emit::<Ping>(cx, &mut heard);
        Seen(window.title.len())
    });
}
