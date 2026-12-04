//! The mistake the scenario of research/attach would make against the crate: a registration
//! function that takes its test sink as `Rc<RefCell<..>>` and hands a clone to every child.
//! Control: the sink is `Arc<Mutex<..>>`. The error has to lead a mod author to the sink.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use di::Builder;

pub struct Window;

#[cfg(not(feature = "captures_rc_sink"))]
pub type Log = Arc<Mutex<Vec<String>>>;
#[cfg(feature = "captures_rc_sink")]
pub type Log = Rc<RefCell<Vec<String>>>;

pub struct Logger {
    pub sink: Option<Log>,
}

#[track_caller]
pub fn register(builder: &mut Builder, sink: Option<Log>) {
    builder.attach(move |_, _: &mut Window| Logger { sink: sink.clone() });
}
