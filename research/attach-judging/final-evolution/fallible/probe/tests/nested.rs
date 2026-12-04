//! A declared nested scope (`Builder::attach_scope`, the block marked EVO-NESTED in di-fallible):
//! the registry makes the nested create, so ONE registration of the status bar serves a create
//! that cannot fail, one that can, and an async one. With `attach(|cx, _| cx.create(..))`, the
//! way step 1 nests, the mod's source fixes all of that (F1, F3 in fallible_async.rs).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

use di::{Builder, Event, Scope};

struct Window {
    title: String,
}
struct StatusBar {
    segments: Vec<String>,
}

enum Render {}
impl Event for Render {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

/// The status bar mod, written once: no `try_`, no `Result`, no `async`.
fn register_statusbar<X: 'static>(builder: &mut Builder<X>) {
    builder.attach_scope(|_, _: &mut Window| StatusBar { segments: Vec::new() }).on::<Render>(|_, _, bar, out| {
        out.push_str(&format!(" status[{}]", bar.segments.join(",")));
    });
}

fn render<X: 'static>(window: &Scope<Window>, cx: di::Cx<'_, X>) -> String {
    let mut out = window.title.clone();
    window.emit::<Render>(cx, &mut &mut out);
    out
}

fn window() -> Window {
    Window { title: "main".to_string() }
}

#[derive(Debug, PartialEq)]
struct NoBattery;

struct YieldOnce(bool);
impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) { Poll::Ready(()) } else { Poll::Pending }
    }
}

fn poll_to_end<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return value;
        }
    }
}

#[test]
fn n1_one_registration_of_a_nested_scope_serves_every_kind_of_create() {
    // A create that cannot fail.
    let mut builder = Builder::new();
    register_statusbar(&mut builder);
    builder.attach(|_, bar: &mut StatusBar| bar.segments.push("clock".to_string()));
    let registry = builder.build();
    let cx = registry.cx();
    let plain = cx.create(window());
    assert_eq!(render(&plain, cx), "main status[clock]");
    assert_eq!(plain.child::<Scope<StatusBar>>().map(|bar| bar.segments.len()), Some(1));

    // A create that can fail: a mod of the nested parent fails, and the error arrives.
    let mut builder = Builder::<NoBattery>::fallible();
    register_statusbar(&mut builder);
    builder.try_attach(|_, _: &mut StatusBar| -> Result<(), NoBattery> { Err(NoBattery) });
    let registry = builder.build();
    assert_eq!(registry.cx().try_create(window()).map(|_| ()), Err(NoBattery));

    // An async create: a mod of the nested parent is async, two levels down.
    let mut builder = Builder::new();
    register_statusbar(&mut builder);
    builder.attach_async(async |_, bar: &mut StatusBar| {
        YieldOnce(false).await;
        bar.segments.push("weather".to_string());
    });
    let registry = builder.build();
    let cx = registry.cx();
    let Ok(loaded) = poll_to_end(cx.create_async(window()));
    assert_eq!(render(&loaded, cx), "main status[weather]");

    // The sync create of the outer parent is still refused, and the message names the nested
    // type that needs the async create.
    let refused = catch_unwind(AssertUnwindSafe(|| cx.create(window()).child_count()));
    let message = refused.err().and_then(|panic| panic.downcast_ref::<String>().cloned()).unwrap_or_default();
    println!("N1 fallible: {message}");
    assert!(message.contains("`nested::StatusBar` has an async mod"), "{message}");
}
