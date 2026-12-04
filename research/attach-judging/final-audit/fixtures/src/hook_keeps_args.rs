//! The arguments of an event can lend a buffer. Control: the hook writes to it. Rejected: the
//! hook keeps the buffer in its child.

use di::{Builder, EventMut};
use editor_core::Window;

pub enum Draw {}

impl EventMut for Draw {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

pub struct Thief(Option<&'static mut String>);

pub fn register(builder: &mut Builder) {
    let attached = builder.attach(|_, _: &mut Window| Thief(None));
    #[cfg(not(feature = "hook_keeps_args"))]
    attached.on_mut::<Draw>(|_, _, thief, out| {
        thief.0 = None;
        out.push('x');
    });
    #[cfg(feature = "hook_keeps_args")]
    attached.on_mut::<Draw>(|_, _, thief, out| {
        thief.0 = Some(&mut **out);
    });
}
