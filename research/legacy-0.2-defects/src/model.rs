//! Instrumented component types. Construction and destruction are written to a shared [`Log`]
//! so the checks can observe exactly when `di` creates and drops each value.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Shared, ordered event log (`new <name>` / `drop <name>`). `Send + Sync`, so it can be captured
/// by the `Send + Sync` closures that `di` requires.
#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    pub fn new() -> Log {
        Log::default()
    }

    pub fn push(&self, event: String) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }

    /// Returns and clears the events recorded so far.
    pub fn drain(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn has(&self, event: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|e| e == event)
    }

    /// Number of values whose name starts with `prefix` that were created and not yet dropped.
    pub fn live(&self, prefix: &str) -> usize {
        let events = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let count = |kind: &str| {
            events
                .iter()
                .filter(|e| {
                    e.strip_prefix(kind)
                        .is_some_and(|name| name.starts_with(prefix))
                })
                .count()
        };
        count("new ") - count("drop ")
    }
}

/// Writes `new <name>` when created and `drop <name>` when dropped.
pub struct Probe {
    name: String,
    log: Log,
}

impl Probe {
    pub fn new(name: impl Into<String>, log: &Log) -> Probe {
        let name = name.into();
        log.push(format!("new {name}"));
        Probe {
            name,
            log: log.clone(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.log.push(format!("drop {}", self.name));
    }
}

macro_rules! probe_types {
    ($($(#[$doc:meta])* $ty:ident),*) => {$(
        $(#[$doc])*
        pub struct $ty(pub Probe);

        impl $ty {
            pub fn new(name: impl Into<String>, log: &Log) -> $ty {
                $ty(Probe::new(name, log))
            }

            pub fn name(&self) -> &str {
                self.0.name()
            }
        }
    )*};
}

probe_types!(
    /// First bridge parent.
    A,
    /// Second bridge parent.
    B,
    /// Bridge or attach child.
    C,
    /// Bridge child type used by the first of two registrations for one pair (check 2).
    C1,
    /// Bridge child type used by the second of two registrations for one pair (check 2).
    C2,
    /// Unrelated bridge partner used to give `C2` shared constructors (check 2).
    D
);

/// Invocation counter that `Send + Sync` closures can capture.
#[derive(Clone, Default)]
pub struct Counter(Arc<AtomicUsize>);

impl Counter {
    pub fn hit(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }

    pub fn get(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}
