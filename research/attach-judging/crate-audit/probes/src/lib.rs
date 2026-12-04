//! Shared helpers of the attack probes: `../audit/common/probe_common.rs` with one change. Its
//! log was an `Rc<RefCell<..>>`, and the constructors the probes register capture the log; what
//! the crate registers has to be `Send + Sync`, so the log is an `Arc<Mutex<..>>` here.

use std::cell::Cell;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Mutex, PoisonError};

pub type Log = Arc<Mutex<Vec<String>>>;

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
        push(&self.log, self.name.clone());
        if self.bomb {
            panic!("{} panics while it is dropped", self.name);
        }
    }
}

pub fn new_log() -> Log {
    Arc::new(Mutex::new(Vec::new()))
}

/// Appends a line. The lock is released before a bomb panics, and a poisoned lock is read anyway.
pub fn push(log: &Log, line: impl Into<String>) {
    log.lock().unwrap_or_else(PoisonError::into_inner).push(line.into());
}

pub fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap_or_else(PoisonError::into_inner))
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
