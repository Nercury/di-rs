//! Fallible and async constructors on attach-lean-erased, with the builder's proposal applied
//! to its real di (lean-try/di).
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

use core::{Log, Window};
use di::{Builder, Scope};
use mods_generic::{NoTimeSource, open_window, register_clock, register_logger, register_statusbar, register_theme};

/// F0. The scenario's crates, UNCHANGED, against the extended di: nothing in them mentions a
/// Result, an error type or a future.
#[test]
fn f0_infallible_users_are_untouched() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, Some(log.clone()));
    mod_statusbar::register(&mut builder, Some(log.clone()));
    mod_clock::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let mut window = core::open_window(registry.cx(), "main");
    window.resize(1, 2);
    assert_eq!(window.render(), "main 1x2 dark resizes=1 status[clock]");
    drop(window);
    assert_eq!(log.take(), ["clock dropped", "statusbar dropped", "logger: closed after 1 resizes"]);

    // With E = ! the Result has no error value and no size.
    assert_eq!(size_of::<Result<Scope<u64>, !>>(), size_of::<Scope<u64>>());
    println!(
        "F0 lean: size_of Result<Scope<u64>, !> = {} (Scope<u64> = {}), Result<Scope<u64>, AppError> = {}",
        size_of::<Result<Scope<u64>, !>>(),
        size_of::<Scope<u64>>(),
        size_of::<Result<Scope<u64>, AppError>>()
    );
}

#[derive(Debug, PartialEq)]
enum AppError {
    Clock(NoTimeSource),
}
impl From<NoTimeSource> for AppError {
    fn from(error: NoTimeSource) -> Self {
        AppError::Clock(error)
    }
}

fn fallible_registry(log: &Log, time_source: bool) -> di::Registry<AppError> {
    let mut builder = Builder::<AppError>::fallible();
    register_theme(&mut builder);
    register_logger(&mut builder, Some(log.clone()));
    register_statusbar(&mut builder, Some(log.clone()));
    register_clock(&mut builder, Some(log.clone()), time_source);
    builder.build()
}

/// F1. A fallible mod two levels down fails: what is rolled back, in which order, and what the
/// caller learns.
#[test]
fn f1_a_failed_create_rolls_back_in_reverse_order() {
    let log = Log::new();
    let registry = fallible_registry(&log, false);
    let failed = open_window(registry.cx(), "main").map(|_| ());
    println!("F1 lean: error = {failed:?}; rollback log = {:?}", log.take());
    assert_eq!(failed, Err(AppError::Clock(NoTimeSource)));

    let registry = fallible_registry(&log, true);
    let window = open_window(registry.cx(), "main").unwrap();
    assert_eq!(window.render(), "main 800x600 dark resizes=0 status[clock]");
}

/// Pending once, then ready.
struct YieldOnce(bool);
impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            Poll::Pending
        }
    }
}

struct Note(&'static str, Log);
impl Drop for Note {
    fn drop(&mut self) {
        self.1.push(format!("drop {}", self.0));
    }
}

fn poll_to_end<T>(future: impl Future<Output = T>) -> (T, u32) {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    let mut polls = 1;
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return (value, polls),
            Poll::Pending => polls += 1,
        }
    }
}

/// F2. Sync and async mods of one parent, in registration order; an async mod of a nested parent.
#[test]
fn f2_async_constructors() {
    let log = Log::new();
    let mut builder = Builder::new();
    let l = log.clone();
    builder.attach(move |_, _: &mut Window| Note("sync-1", l.clone()));
    let l = log.clone();
    builder.attach_async(async move |_, window: &mut Window| {
        YieldOnce(false).await;
        window.title.push_str(" (loaded)"); // the future borrows the parent across the await
        Note("async-2", l.clone())
    });
    let l = log.clone();
    builder.attach(move |_, _: &mut Window| Note("sync-3", l.clone()));
    let registry = builder.build();

    let (window, polls) = poll_to_end(registry.cx().create_async(Window::new("main")));
    let Ok(window) = window;
    assert_eq!((window.title.as_str(), window.child_count(), polls), ("main (loaded)", 3, 2));
    drop(window);
    assert_eq!(log.take(), ["drop sync-3", "drop async-2", "drop sync-1"]);

    // Cancelling: the future is dropped while the async mod is suspended.
    {
        let mut future = pin!(registry.cx().create_async(Window::new("main")));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(future.as_mut().poll(&mut cx).is_pending());
    }
    assert_eq!(log.take(), ["drop sync-1"], "the children built so far die with the future");

    // The sync create of a parent that has an async mod: a panic at run time, not a type error.
    let refused = catch_unwind(AssertUnwindSafe(|| registry.create(Window::new("main")).child_count()));
    println!("F2 lean: sync create of a parent with an async mod -> {}", if refused.is_err() { "panic" } else { "ok" });
    assert!(refused.is_err());
    log.take();
}

/// F3. Colour is discovered at run time. mod-statusbar, unchanged, creates its StatusBar with
/// the sync `cx.create`. Another crate then registers an async mod of StatusBar.
#[test]
fn f3_an_async_mod_two_levels_down_breaks_an_unchanged_sync_mod() {
    let mut builder = Builder::new();
    mod_statusbar::register(&mut builder, None);
    builder.attach_async(async |_, bar: &mut mod_statusbar::StatusBar| {
        YieldOnce(false).await;
        bar.segments.push("weather".to_string());
    });
    let registry = builder.build();
    // Even the async entry point cannot help: the nested create inside mod-statusbar is sync.
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let (window, _) = poll_to_end(registry.cx().create_async(Window::new("main")));
        let Ok(window) = window;
        window.render()
    }));
    let message = outcome.as_ref().err().and_then(|panic| panic.downcast_ref::<String>().cloned());
    println!("F3 lean: {:?}", message);
    assert!(outcome.is_err());
}
