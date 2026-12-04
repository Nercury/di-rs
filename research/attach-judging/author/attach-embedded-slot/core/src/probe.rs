//! Test scaffolding shared by the scenario crates: a sink the app reads to see what was dropped
//! and in which order. Nothing here is part of the design under test.

use std::cell::RefCell;
use std::rc::Rc;

/// An ordered record of lines. The app keeps one handle and reads it after a drop.
pub type Sink = Rc<RefCell<Vec<String>>>;

/// Writes `"<what> dropped"` into a sink when dropped. Made without a sink it does nothing and
/// takes one null pointer, so the measurements leave it out by passing `None`.
pub struct DropNote(Option<Box<(Sink, &'static str)>>);

impl DropNote {
    pub fn none() -> Self {
        DropNote(None)
    }

    pub fn new(what: &'static str, sink: Option<&Sink>) -> Self {
        DropNote(sink.map(|sink| Box::new((sink.clone(), what))))
    }
}

impl Drop for DropNote {
    fn drop(&mut self) {
        if let Some(note) = &self.0 {
            let (sink, what) = &**note;
            sink.borrow_mut().push(format!("{what} dropped"));
        }
    }
}
