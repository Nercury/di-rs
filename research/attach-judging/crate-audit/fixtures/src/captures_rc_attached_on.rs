//! `Attached::on`: a hook with a child that captures an `Rc`. Control: an atomic in an `Arc`.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use di::{Builder, Event};

pub struct Doc;
pub struct Child;
pub enum Shared {}
impl Event for Shared {
    type Parent = Doc;
    type Args<'a> = u32;
}

#[cfg(not(feature = "captures_rc_attached_on"))]
pub fn register(builder: &mut Builder) {
    let calls = Arc::new(AtomicU32::new(0));
    builder
        .attach(|_, _: &mut Doc| Child)
        .on::<Shared>(move |_, _, _, total| *total += calls.fetch_add(1, Ordering::Relaxed));
}

#[cfg(feature = "captures_rc_attached_on")]
pub fn register(builder: &mut Builder) {
    let calls = Rc::new(Cell::new(0u32));
    builder.attach(|_, _: &mut Doc| Child).on::<Shared>(move |_, _, _, total| *total += calls.replace(calls.get() + 1));
}
