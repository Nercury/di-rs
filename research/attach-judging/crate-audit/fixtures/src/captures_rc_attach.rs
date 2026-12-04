//! `Builder::attach`: a constructor that captures an `Rc`. Control: the same counter as an
//! atomic in an `Arc`; the child holds an `Rc` in both forms, which is allowed.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use di::Builder;

pub struct Doc;
pub struct Nth(pub Rc<Cell<u32>>);

#[cfg(not(feature = "captures_rc_attach"))]
pub fn register(builder: &mut Builder) {
    let seen = Arc::new(AtomicU32::new(0));
    builder.attach(move |_, _: &mut Doc| Nth(Rc::new(Cell::new(seen.fetch_add(1, Ordering::Relaxed)))));
}

#[cfg(feature = "captures_rc_attach")]
pub fn register(builder: &mut Builder) {
    let seen = Rc::new(Cell::new(0u32));
    builder.attach(move |_, _: &mut Doc| Nth(Rc::new(Cell::new(seen.replace(seen.get() + 1)))));
}
