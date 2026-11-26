//! Measurement scaffolding: panic capture with the source location that raised the panic, and a
//! watchdog that turns a deadlock into a reportable outcome instead of hanging the process.

use std::any::Any;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, ThreadId};
use std::time::Duration;

/// A panic seen by the hook: where it was raised and its message.
#[derive(Clone, Debug)]
pub struct PanicReport {
    pub location: String,
    pub message: String,
}

impl fmt::Display for PanicReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "panic {:?} at {}", self.message, self.location)
    }
}

/// Last panic per thread, written by the hook so that `catch` can report the location of a panic
/// that `catch_unwind` only returns as an opaque payload.
static LAST_PANIC: Mutex<Vec<(ThreadId, PanicReport)>> = Mutex::new(Vec::new());

/// Replaces the default hook with a one-line `[panic] ...` report on stderr and records the panic.
pub fn install_panic_hook() {
    panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", short_path(l.file()), l.line()))
            .unwrap_or_else(|| "<unknown>".to_string());
        let message = info
            .payload_as_str()
            .unwrap_or("<non-string payload>")
            .to_string();
        let current = thread::current();
        eprintln!(
            "[panic] thread '{}' at {}: {}",
            current.name().unwrap_or("<unnamed>"),
            location,
            message
        );
        let mut last = LAST_PANIC.lock().unwrap_or_else(PoisonError::into_inner);
        last.retain(|(id, _)| *id != current.id());
        last.push((current.id(), PanicReport { location, message }));
    }));
}

/// Shortens absolute source paths: `di` sources become `di/src/...`, std sources `library/...`,
/// and this crate's own (relative) paths are kept as they are.
fn short_path(file: &str) -> String {
    let unix = file.replace('\\', "/");
    if let Some(i) = unix.find("/library/") {
        return unix[i + 1..].to_string();
    }
    if !Path::new(file).is_absolute() {
        return unix;
    }
    match unix.rfind("/src/") {
        Some(i) => format!("di{}", &unix[i..]),
        None => unix,
    }
}

fn payload_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string payload>".to_string()
    }
}

/// Runs `f`, converting a panic into a `PanicReport` that includes the panic location.
pub fn catch<T>(f: impl FnOnce() -> T) -> Result<T, PanicReport> {
    panic::catch_unwind(AssertUnwindSafe(f)).map_err(|payload| {
        let id = thread::current().id();
        let last = LAST_PANIC.lock().unwrap_or_else(PoisonError::into_inner);
        last.iter()
            .rev()
            .find(|(tid, _)| *tid == id)
            .map(|(_, report)| report.clone())
            .unwrap_or_else(|| PanicReport {
                location: "<unknown>".to_string(),
                message: payload_message(&*payload),
            })
    })
}

/// Outcome of a closure run under the watchdog.
pub enum Outcome<T> {
    Done(T),
    Panicked(PanicReport),
    TimedOut(Duration),
}

impl<T: fmt::Debug> fmt::Display for Outcome<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Outcome::Done(v) => write!(f, "completed: {v:?}"),
            Outcome::Panicked(report) => write!(f, "{report}"),
            Outcome::TimedOut(t) => write!(f, "DEADLOCK (no progress within {} ms)", t.as_millis()),
        }
    }
}

/// Runs `f` on a named thread and waits at most `timeout`. A thread that does not finish in time
/// is deadlocked by construction in these checks; it is left blocked (it only holds locks of its
/// own private `Deps`) and the process exits normally afterwards.
pub fn run_with_timeout<T, F>(name: &str, timeout: Duration, f: F) -> Outcome<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            let _ = tx.send(catch(f));
        })
        .expect("spawn watchdog thread");
    match rx.recv_timeout(timeout) {
        Ok(Ok(v)) => Outcome::Done(v),
        Ok(Err(report)) => Outcome::Panicked(report),
        Err(RecvTimeoutError::Timeout) => Outcome::TimedOut(timeout),
        Err(RecvTimeoutError::Disconnected) => Outcome::Panicked(PanicReport {
            location: "<watchdog>".to_string(),
            message: "thread ended without reporting".to_string(),
        }),
    }
}
