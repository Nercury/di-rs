//! `Attached::on_mut`: a hook with a child that captures an `Rc`. Control: an atomic in an `Arc`.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use di::{Builder, EventMut};

pub struct Doc;
pub struct Child;
pub enum Exclusive {}
impl EventMut for Exclusive {
    type Parent = Doc;
    type Args<'a> = u32;
}

#[cfg(not(feature = "captures_rc_attached_on_mut"))]
pub fn register(builder: &mut Builder) {
    let calls = Arc::new(AtomicU32::new(0));
    builder
        .attach(|_, _: &mut Doc| Child)
        .on_mut::<Exclusive>(move |_, _, _, total| *total += calls.fetch_add(1, Ordering::Relaxed));
}

#[cfg(feature = "captures_rc_attached_on_mut")]
pub fn register(builder: &mut Builder) {
    let calls = Rc::new(Cell::new(0u32));
    builder
        .attach(|_, _: &mut Doc| Child)
        .on_mut::<Exclusive>(move |_, _, _, total| *total += calls.replace(calls.get() + 1));
}
