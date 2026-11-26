//! Contracts shared by route (b) features. A descriptor's `provides`/`requires` entries name
//! traits of this crate, and the generated wiring passes services as `&dyn Trait`, so rustc
//! checks every descriptor against the code it describes.
#![forbid(unsafe_code)]

use std::cell::RefCell;

pub trait Log {
    fn log(&self, line: &str);
}
pub trait Mail {
    fn send(&self, to: &str) -> String;
}
pub trait Metrics {
    fn incr(&self, key: &str);
}
pub trait Cache {}
pub trait Queue {}
pub trait Unix {}
pub trait DevTool {}
pub trait BuildTool {}
pub trait CycA {}
pub trait CycB {}

thread_local! {
    static JOURNAL: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Constructors record themselves here, so the app can print the construction order.
pub fn journal(entry: &str) {
    JOURNAL.with(|j| j.borrow_mut().push(entry.to_owned()));
}

pub fn journal_entries() -> Vec<String> {
    JOURNAL.with(|j| j.borrow().clone())
}
