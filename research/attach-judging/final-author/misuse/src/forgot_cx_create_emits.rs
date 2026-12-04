//! Mod author: a mod whose value is a parent with a patch point of its own forgets to create the
//! value through `cx`. Because its hook emits on the value, the compiler notices. (A mod that
//! never emits on its value is not caught: see `src/bin/forgot_cx_create.rs`.)

use di::Event;
use editor_core::{Render, Window};

pub struct Gutter {
    pub width: u32,
}

pub enum Painted {}

impl Event for Painted {
    type Parent = Gutter;
    type Args<'a> = &'a mut String;
}

pub fn register(builder: &mut di::Builder) {
    #[cfg(not(feature = "forgot_cx_create_emits"))]
    let attached = builder.attach(|cx, _: &mut Window| cx.create(Gutter { width: 4 }));
    #[cfg(feature = "forgot_cx_create_emits")]
    let attached = builder.attach(|_, _: &mut Window| Gutter { width: 4 });
    attached.on::<Render>(|cx, _, gutter, render| gutter.emit::<Painted>(cx, &mut &mut *render.out));
}
