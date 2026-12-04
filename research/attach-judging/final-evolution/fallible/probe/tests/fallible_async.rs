//! Fallible and async constructors on `di-fallible` (a patched copy of the build under test:
//! `Builder<X = !>`, `try_attach`, `Cx::try_create`, `attach_async`, `Cx::create_async`).
//!
//! F0: the scenario's crates, unchanged. F1, F5: the same crates with the changes a fallible app
//! needs of them (../scenario-generic, 13 changed lines in 5 crates). F2 to F4: async.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

use di::{Builder, Cx, Registry, Scope};

/// F0. The scenario's five crates, UNCHANGED, against the extended di: nothing in them mentions
/// a `Result`, an error type or a future.
#[test]
fn f0_infallible_sync_users_are_untouched() {
    use editor_core::{Log, Window, WindowOps, open_window};

    let log = Log::new();
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, Some(log.clone()));
    mod_statusbar::register(&mut builder, Some(log.clone()));
    mod_clock::register(&mut builder, Some(log.clone()));
    let registry: Registry = builder.build();
    let cx: Cx<'_> = registry.cx();
    let mut window: Scope<Window> = open_window(cx, "main");
    window.resize(cx, 1, 2);
    assert_eq!(window.render(cx), "main 1x2 dark resizes=1 status[clock]");
    drop(window);
    assert_eq!(log.take(), ["clock dropped", "statusbar dropped", "logger: closed after 1 resizes"]);

    // With X = ! the Result has no error value and no size.
    assert_eq!(size_of::<Result<Scope<u64>, !>>(), size_of::<Scope<u64>>());
    assert_eq!(size_of::<Cx<'_>>(), 16);
    assert_eq!(size_of::<Scope<Window>>(), size_of::<Window>() + 16);
    println!(
        "F0 fallible: size_of Result<Scope<u64>, !> = {} (Scope<u64> = {}), Result<Scope<u64>, AppError> = {}",
        size_of::<Result<Scope<u64>, !>>(),
        size_of::<Scope<u64>>(),
        size_of::<Result<Scope<u64>, AppError>>()
    );
}

#[derive(Debug, PartialEq)]
struct NoBattery;

#[derive(Debug, PartialEq)]
enum AppError {
    Power(NoBattery),
}
impl From<NoBattery> for AppError {
    fn from(error: NoBattery) -> Self {
        AppError::Power(error)
    }
}

/// A fallible mod of the status bar: the only bound that mentions an error is its own.
struct Battery;
fn register_battery<X: From<NoBattery> + 'static>(builder: &mut Builder<X>, present: bool) {
    builder.try_attach(move |_, bar: &mut generic_statusbar::StatusBar| {
        if !present {
            return Err(NoBattery);
        }
        bar.segments.push("battery".to_string());
        Ok(Battery)
    });
}

fn fallible_registry(log: &generic_core::Log, battery: bool) -> Registry<AppError> {
    let mut builder = Builder::<AppError>::fallible();
    generic_theme::register(&mut builder);
    generic_logger::register(&mut builder, Some(log.clone()));
    generic_statusbar::register(&mut builder, Some(log.clone()));
    generic_clock::register(&mut builder, Some(log.clone()));
    register_battery(&mut builder, battery);
    builder.build()
}

/// F1. A fallible mod two levels down fails: what is rolled back, in which order, and what the
/// caller learns.
#[test]
fn f1_a_failed_create_rolls_back_in_reverse_order() {
    use generic_core::{Log, WindowOps, open_window};

    let log = Log::new();
    let registry = fallible_registry(&log, false);
    let failed = open_window(registry.cx(), "main").map(|_| ());
    let rolled_back = log.take();
    println!("F1 fallible: error = {failed:?}; rollback log = {rolled_back:?}");
    assert_eq!(failed, Err(AppError::Power(NoBattery)));
    // The window had its logger and, inside the status bar, the clock, when the battery failed.
    assert_eq!(rolled_back, ["clock dropped", "statusbar dropped", "logger: closed after 0 resizes"]);

    let registry = fallible_registry(&log, true);
    let cx = registry.cx();
    let mut window = open_window(cx, "main").unwrap();
    window.resize(cx, 3, 4);
    assert_eq!(window.render(cx), "main 3x4 dark resizes=1 status[clock,battery]");
}

/// F5. The same generic crates in an app without errors: the caller's `Result` has no error
/// value, so `let Ok(..)` is irrefutable. The app changes one line per create.
#[test]
fn f5_the_generic_crates_serve_an_app_without_errors() {
    use generic_core::{Log, WindowOps, open_window};

    let log = Log::new();
    let mut builder = Builder::new();
    generic_theme::register(&mut builder);
    generic_logger::register(&mut builder, Some(log.clone()));
    generic_statusbar::register(&mut builder, Some(log.clone()));
    generic_clock::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let cx = registry.cx();
    let Ok(mut window) = open_window(cx, "main");
    window.resize(cx, 1, 2);
    assert_eq!(window.render(cx), "main 1x2 dark resizes=1 status[clock]");
}

/// Pending once, then ready.
struct YieldOnce(bool);
impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) { Poll::Ready(()) } else { Poll::Pending }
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

struct Note(&'static str, editor_core::Log);
impl Drop for Note {
    fn drop(&mut self) {
        self.1.push(format!("drop {}", self.0));
    }
}
struct First(#[allow(dead_code)] Note);
struct Second(#[allow(dead_code)] Note);
struct Third(#[allow(dead_code)] Note);

/// F2. Sync and async mods of one parent, in registration order; cancelling; the sync create.
#[test]
fn f2_async_constructors() {
    use editor_core::{Log, Window};

    let log = Log::new();
    let mut builder = Builder::new();
    let l = log.clone();
    builder.attach(move |_, _: &mut Window| First(Note("sync-1", l.clone())));
    let l = log.clone();
    builder.attach_async(async move |_, window: &mut Window| {
        YieldOnce(false).await;
        window.title.push_str(" (loaded)"); // the future borrows the parent across the await
        Second(Note("async-2", l.clone()))
    });
    let l = log.clone();
    builder.attach(move |_, _: &mut Window| Third(Note("sync-3", l.clone())));
    let registry = builder.build();

    let (window, polls) = poll_to_end(registry.cx().create_async(Window::new("main")));
    let Ok(window) = window;
    assert_eq!((window.title.as_str(), window.child_count(), polls), ("main (loaded)", 3, 2));
    drop(window);
    assert_eq!(log.take(), ["drop sync-3", "drop async-2", "drop sync-1"]);

    // Cancelling: the future is dropped while the async mod is suspended.
    {
        let mut future = pin!(registry.cx().create_async(Window::new("main")));
        assert!(future.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    }
    assert_eq!(log.take(), ["drop sync-1"], "the children built so far die with the future");

    // The sync create of a parent that has an async mod: a panic at run time, not a type error.
    let refused = catch_unwind(AssertUnwindSafe(|| registry.cx().create(Window::new("main")).child_count()));
    let message = refused.err().and_then(|panic| panic.downcast_ref::<String>().cloned());
    println!("F2 fallible: sync create of a parent with an async mod -> {message:?}");
    assert!(message.is_some_and(|message| message.contains("has an async mod")));
    log.take();
}

/// F3. Colour is discovered at run time. mod-statusbar, unchanged, creates its StatusBar with
/// the sync `cx.create`. Another crate then registers an async mod of StatusBar.
#[test]
fn f3_an_async_mod_two_levels_down_breaks_an_unchanged_sync_mod() {
    use editor_core::{Window, WindowOps};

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
        window.render(registry.cx())
    }));
    let message = outcome.err().and_then(|panic| panic.downcast_ref::<String>().cloned());
    println!("F3 fallible: {message:?}");
    assert!(message.is_some_and(|message| message.contains("`mod_statusbar::StatusBar` has an async mod")));
}

/// F4. An async constructor that fails, in a fallible app, after a sync one succeeded.
#[test]
fn f4_a_failing_async_constructor_rolls_back() {
    use editor_core::{Log, Window};

    let log = Log::new();
    let mut builder = Builder::<AppError>::fallible();
    let l = log.clone();
    builder.attach(move |_, _: &mut Window| First(Note("sync-1", l.clone())));
    builder.try_attach_async(async |_, _: &mut Window| -> Result<Battery, NoBattery> {
        YieldOnce(false).await;
        Err(NoBattery)
    });
    let l = log.clone();
    builder.attach(move |_, _: &mut Window| Third(Note("never", l.clone())));
    let registry = builder.build();
    let (outcome, polls) = poll_to_end(registry.cx().create_async(Window::new("main")));
    assert_eq!((outcome.map(|_| ()), polls), (Err(AppError::Power(NoBattery)), 2));
    assert_eq!(log.take(), ["drop sync-1"]);
}
