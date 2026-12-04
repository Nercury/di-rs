//! Shared helpers of the break-it probes (judge-audit scratch code).
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;

pub type Log = Rc<RefCell<Vec<String>>>;

thread_local! {
    pub static LIVE: Cell<i64> = const { Cell::new(0) };
    pub static MADE: Cell<i64> = const { Cell::new(0) };
}

pub fn live() -> i64 {
    LIVE.with(Cell::get)
}

pub fn made() -> i64 {
    MADE.with(Cell::get)
}

/// Counts itself while alive and writes its name to the log when dropped. With `bomb`, its drop
/// panics after logging.
pub struct Noisy {
    pub name: String,
    pub log: Log,
    pub bomb: bool,
}

impl Noisy {
    pub fn new(name: impl Into<String>, log: &Log) -> Noisy {
        LIVE.with(|live| live.set(live.get() + 1));
        MADE.with(|made| made.set(made.get() + 1));
        Noisy { name: name.into(), log: log.clone(), bomb: false }
    }

    pub fn bomb(name: impl Into<String>, log: &Log) -> Noisy {
        let mut noisy = Noisy::new(name, log);
        noisy.bomb = true;
        noisy
    }
}

impl Drop for Noisy {
    fn drop(&mut self) {
        LIVE.with(|live| live.set(live.get() - 1));
        self.log.borrow_mut().push(self.name.clone());
        if self.bomb {
            panic!("{} panics while it is dropped", self.name);
        }
    }
}

pub fn new_log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

pub fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

/// Runs `f` with the panic message silenced; returns the panic message if it panicked.
pub fn caught<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    panic::set_hook(hook);
    result.map_err(|payload| match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload.downcast::<&str>().map(|message| message.to_string()).unwrap_or_default(),
    })
}

pub fn report(candidate: &str, id: &str, verdict: &str, detail: impl std::fmt::Display) {
    println!("PROBE {candidate} {id} {verdict}: {detail}");
}

/// Rough stack position, to measure the stack a call chain used.
#[inline(never)]
pub fn stack_mark() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}
