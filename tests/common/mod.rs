//! Shared by the test files of this directory: a panic caught with its message and its place,
//! and values that record what happens to them.

// Every test file uses its own part of this module.
#![allow(dead_code)]

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

thread_local! {
    /// Where the last panic of this thread was raised, while `panic_of` is listening on it.
    static RAISED_AT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Runs `f` with its panic output silenced; returns the panic's message and where it was raised.
///
/// The panic hook is one per process and the tests run on several threads, so a hook is installed
/// once that stays silent only for threads that are inside this function.
pub fn panic_of<R>(f: impl FnOnce() -> R) -> Option<(String, String)> {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        let default = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let listening = RAISED_AT.with(|raised_at| match &mut *raised_at.borrow_mut() {
                Some(at) => {
                    *at = info
                        .location()
                        .map(|location| location.to_string())
                        .unwrap_or_default();
                    true
                }
                None => false,
            });
            if !listening {
                default(info);
            }
        }));
    });
    RAISED_AT.with(|raised_at| *raised_at.borrow_mut() = Some(String::new()));
    let result = catch_unwind(AssertUnwindSafe(f));
    let raised_at = RAISED_AT
        .with(|raised_at| raised_at.borrow_mut().take())
        .unwrap_or_default();
    let payload = result.err()?;
    let message = match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload
            .downcast::<&str>()
            .map(|message| message.to_string())
            .unwrap_or_default(),
    };
    Some((message, raised_at))
}

/// A list of lines that values append to and a test reads.
///
/// It is `Send + Sync`: constructors capture it to hand it to the children they build, and what
/// a registered closure captures has to be.
#[derive(Clone, Default)]
pub struct Trace(Arc<Mutex<Vec<String>>>);

impl Trace {
    pub fn push(&self, line: impl Into<String>) {
        self.lines().push(line.into());
    }

    /// Removes and returns the lines written so far.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.lines())
    }

    fn lines(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        // A value that panics in its `Drop` does so after it wrote its line, with the lock
        // released; a poisoned lock would only hide what the test is about.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Records its drop as `drop <name>`.
pub struct Noisy(pub &'static str, pub Trace);

impl Drop for Noisy {
    fn drop(&mut self) {
        self.1.push(format!("drop {}", self.0));
    }
}

/// Runs `future` to completion on this thread: a minimal executor for the async creates.
pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Wake, Waker};

    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let mut future = std::pin::pin!(future);
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::park();
    }
}

/// A future that is pending on its first poll and ready on the second, so that an async
/// constructor that awaits it really suspends.
pub async fn yield_now() {
    let mut yielded = false;
    std::future::poll_fn(|context| {
        if yielded {
            std::task::Poll::Ready(())
        } else {
            yielded = true;
            context.waker().wake_by_ref();
            std::task::Poll::Pending
        }
    })
    .await
}
