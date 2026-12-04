//! Fallible and async constructors on attach-static, built into a copy of its real di
//! (static-try/di): with the registry, its index parameters, and nested creates. The builder's
//! sketch showed bare lists only.
use std::cell::RefCell;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use core::{OpenWindow, Window, WindowMod};
use di::{AsyncCreate, AsyncMod, Create, Failed, Mod, Never, Registry, Scope, TryCreate, TryMod};
use mod_statusbar::{Attached, StatusBar};

type Sink = Rc<RefCell<Vec<String>>>;
fn take(sink: &Sink) -> Vec<String> {
    std::mem::take(&mut *sink.borrow_mut())
}

/// F0. The scenario's crates, unchanged, against the extended di.
#[test]
fn f0_infallible_users_are_untouched() {
    let sink = Sink::default();
    let registry = Registry::new()
        .with(core::register())
        .with(mod_theme::register())
        .with(mod_logger::register(Some(sink.clone())))
        .with(mod_statusbar::register(Some(sink.clone())))
        .with(mod_clock::register(Some(sink.clone())));
    let mut window = core::open_window(&registry, "main");
    window.resize(1, 2);
    assert_eq!(window.render(), "main 1x2 dark resizes=1 status[clock]");
    drop(window);
    assert_eq!(take(&sink), ["clock", "statusbar", "logger: closed after 1 resizes"]);
}

// ---- fallible ---------------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
struct NoTimeSource;

/// A fallible mod of StatusBar.
struct FallibleClock {
    time_source: bool,
}
struct Ticking;

impl<C> TryMod<StatusBar, C> for FallibleClock {
    type Child = Ticking;
    type Error = NoTimeSource;

    fn try_attach(&self, bar: &mut StatusBar, _cx: &C) -> Result<Ticking, NoTimeSource> {
        if !self.time_source {
            return Err(NoTimeSource);
        }
        bar.segments.push("clock".to_string());
        Ok(Ticking)
    }
}

/// What mod-statusbar has to add so that an app with a fallible mod of StatusBar can use it:
/// a second impl, bounded by `TryCreate`, whose error is whatever creating a StatusBar may fail
/// with; and a second registration function.
struct TryAttachStatusBar {
    drop_log: Option<Sink>,
}

impl<C, I> TryMod<Window, C, I> for TryAttachStatusBar
where
    C: TryCreate<StatusBar, I>,
{
    type Child = Attached<C::Children>;
    type Error = C::Error;

    fn try_attach(&self, _window: &mut Window, cx: &C) -> Result<Self::Child, Self::Error> {
        Ok(Attached(cx.try_create(StatusBar::new(self.drop_log.clone()))?))
    }
}

/// What the base crate has to add: a fallible twin of `open_window`.
fn try_open_window<C, I>(cx: &C, title: &str) -> Result<Scope<Window, C::Children>, C::Error>
where
    C: TryCreate<Window, I>,
    C::Children: WindowMod,
{
    cx.try_create(Window::new(title))
}

#[test]
fn f1_fallible_mod_two_levels_down() {
    let sink = Sink::default();
    let registry = |time_source: bool| {
        Registry::new()
            .with(core::register())
            .with(mod_theme::register())
            .with(mod_logger::register(Some(sink.clone())))
            .with(di::parent::<StatusBar>())
            .with(di::try_attach::<Window, _>(TryAttachStatusBar { drop_log: Some(sink.clone()) }))
            .with(di::try_attach::<StatusBar, _>(FallibleClock { time_source }))
    };

    let failing = registry(false);
    let failed = try_open_window(&failing, "main").map(|_| ());
    println!("F1 static: error = {failed:?}");
    println!("F1 static: error type = {}", std::any::type_name_of_val(&failed));
    // The error value says where it failed: the window's last mod, whose status bar's last mod.
    assert_eq!(failed, Err(Failed::Last(Failed::Last(NoTimeSource))));
    assert_eq!(take(&sink), ["statusbar", "logger: closed after 0 resizes"]);

    let working = registry(true);
    let window = try_open_window(&working, "main").unwrap();
    assert_eq!(window.render(), "main 800x600 dark resizes=0 status[clock]");
}

/// A registry in which nothing can fail, created through the fallible path: no error value.
#[test]
fn f1b_nothing_fallible_costs_nothing() {
    let registry = Registry::new().with(core::register()).with(mod_theme::register()).with(mod_logger::register(None));
    let created: Result<_, Never> = try_open_window(&registry, "main");
    let Ok(window) = created;
    assert_eq!(window.render(), "main 800x600 dark resizes=0");
    let plain = core::open_window(&registry, "main");
    assert_eq!(size_of_val(&plain), size_of::<Result<Scope<Window, (mod_logger::ResizeLog, ((), ()))>, Never>>());
}

// ---- async ------------------------------------------------------------------------------------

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

/// An async mod of StatusBar.
struct Weather;
struct Forecast;
impl<C> AsyncMod<StatusBar, C> for Weather {
    type Child = Forecast;
    async fn attach(&self, bar: &mut StatusBar, _cx: &C) -> Forecast {
        YieldOnce(false).await;
        bar.segments.push("weather".to_string());
        Forecast
    }
}

/// The third impl mod-statusbar needs, for apps with an async mod of StatusBar.
struct AsyncAttachStatusBar;
impl<C, I> AsyncMod<Window, C, I> for AsyncAttachStatusBar
where
    C: AsyncCreate<StatusBar, I>,
{
    type Child = Attached<C::Children>;
    async fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
        Attached(cx.create_async(StatusBar::new(None)).await)
    }
}

/// And the base crate's third twin.
async fn open_window_async<C, I>(cx: &C, title: &str) -> Scope<Window, C::Children>
where
    C: AsyncCreate<Window, I>,
    C::Children: WindowMod,
{
    cx.create_async(Window::new(title)).await
}

#[test]
fn f2_async_mod_two_levels_down() {
    let registry = Registry::new()
        .with(core::register())
        .with(mod_theme::register())
        .with(mod_logger::register(None))
        .with(di::parent::<StatusBar>())
        .with(di::attach_async::<Window, _>(AsyncAttachStatusBar))
        .with(mod_clock::register(None))
        .with(di::attach_async::<StatusBar, _>(Weather));

    let future = open_window_async(&registry, "main");
    println!("F2 static: the whole nested create is one unboxed future of {} bytes", size_of_val(&future));
    let (window, polls) = poll_to_end(future);
    assert_eq!(polls, 2);
    assert_eq!(window.render(), "main 800x600 dark resizes=0 status[clock,weather]");
}

// ---- Send futures in generic code ---------------------------------------------------------------

struct Job(u32);
struct Stamp;
struct Stamped(u32);
impl<C> AsyncMod<Job, C> for Stamp {
    type Child = Stamped;
    async fn attach(&self, job: &mut Job, _cx: &C) -> Stamped {
        YieldOnce(false).await;
        Stamped(job.0 * 2)
    }
}

/// Generic over the registry: nothing here says `Send`.
async fn open_job<C, I>(cx: &C, n: u32) -> Scope<Job, C::Children>
where
    C: AsyncCreate<Job, I>,
{
    cx.create_async(Job(n)).await
}

fn assert_send<T: Send>(value: T) -> T {
    value
}

#[test]
fn f3_the_future_of_generic_code_is_send_when_its_parts_are() {
    let registry = Registry::new().with(di::parent::<Job>()).with(di::attach_async::<Job, _>(Stamp));
    // Checked at this call, where the registry type is concrete: no bound was written anywhere.
    let future = assert_send(open_job(&registry, 21));
    let (job, _) = poll_to_end(future);
    assert_eq!(job.child::<Stamped, _>().0, 42);
}

/// A sync create of a parent with an async mod, and an infallible create of a parent with a
/// fallible mod, are compile errors: see the evo-fail bins.
#[allow(dead_code)]
fn unused(_: &dyn Fn(&dyn Mod<Window, (), Child = ()>), _: &dyn Create<Window, (), Children = ()>) {}
