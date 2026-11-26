//! Route (b) feature that provides `Log` and requires nothing; the app's generated wiring
//! constructs it first.
#![forbid(unsafe_code)]

use std::cell::RefCell;

use b_contracts::{Log, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct ConsoleLog {
    lines: RefCell<Vec<String>>,
}

impl ConsoleLog {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        journal("b-log");
        ConsoleLog { lines: RefCell::new(Vec::new()) }
    }

    pub fn lines(&self) -> Vec<String> {
        self.lines.borrow().clone()
    }
}

impl Log for ConsoleLog {
    fn log(&self, line: &str) {
        self.lines.borrow_mut().push(line.to_owned());
    }
}
