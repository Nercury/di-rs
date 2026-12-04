//! The second thread case of the plan: a whole scope moves to another thread when all its values
//! are `Send`. Runs against `di-sendable`: the islands change plus children stored as
//! `dyn Any + Send` (three more changed lines).

use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread;

use di::{Builder, Cx, Event, EventMut, Registry, Scope};

struct Window {
    title: String,
    size: (u32, u32),
}

enum Resized {}
impl EventMut for Resized {
    type Parent = Window;
    type Args<'a> = (u32, u32);
}

enum Render {}
impl Event for Render {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

/// The scenario's logger: a plain struct. Nothing in it had to change to cross a thread.
struct Logger {
    resizes: u32,
}

struct StatusBar {
    segments: Vec<String>,
}

struct Clock {
    ticks: u64,
}

fn registry() -> Registry {
    let mut builder = Builder::new();
    builder.attach(|_, window: &mut Window| window.title.push('*'));
    builder
        .attach(|_, _: &mut Window| Logger { resizes: 0 })
        .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
        .on::<Render>(|_, _, logger, out| out.push_str(&format!(" resizes={}", logger.resizes)));
    // A child that is a scope of its own, with its own child: the whole tree moves.
    builder
        .attach(|cx, _: &mut Window| cx.create(StatusBar { segments: Vec::new() }))
        .on::<Render>(|_, _, bar, out| out.push_str(&format!(" status[{}]", bar.segments.join(","))));
    builder.attach(|_, bar: &mut StatusBar| {
        bar.segments.push("clock".to_string());
        Clock { ticks: 0 }
    });
    builder.build()
}

fn window(cx: Cx<'_>, title: &str) -> Scope<Window> {
    cx.create(Window { title: title.to_string(), size: (800, 600) })
}

fn render(window: &Scope<Window>, cx: Cx<'_>) -> String {
    let mut out = format!("{} {}x{}", window.title, window.size.0, window.size.1);
    window.emit::<Render>(cx, &mut &mut out);
    out
}

fn resize(window: &mut Scope<Window>, cx: Cx<'_>, width: u32, height: u32) {
    window.size = (width, height);
    window.emit_mut::<Resized>(cx, &mut (width, height));
}

fn assert_send<T: Send>(value: T) -> T {
    value
}

/// Compiles only if `$type` does NOT implement `$trait`.
macro_rules! assert_not {
    ($type:ty: $trait:ident) => {
        const _: fn() = || {
            trait Ambiguous<A> {
                fn check() {}
            }
            impl<T: ?Sized> Ambiguous<()> for T {}
            impl<T: ?Sized + $trait> Ambiguous<u8> for T {}
            let _ = <$type as Ambiguous<_>>::check;
        };
    };
}

// A scope is `Send` when its parent is. It is not `Sync`: children are `Send` only.
assert_not!(Scope<Window>: Sync);
assert_not!(Scope<std::rc::Rc<u8>>: Send);

#[test]
fn d1_a_whole_scope_moves_to_another_thread_and_back() {
    let registry = registry();
    let registry = &registry;
    let cx = registry.cx();
    let mut main = assert_send(window(cx, "main"));
    resize(&mut main, cx, 1, 2);
    assert_eq!(size_of::<Scope<Window>>(), size_of::<Window>() + 16, "the same 16 bytes as in step 1");

    let (main, there) = thread::scope(|threads| {
        threads
            .spawn(move || {
                // Another island now owns the window, its logger, its status bar and the clock.
                let cx = registry.cx();
                resize(&mut main, cx, 3, 4);
                main.child_mut::<Scope<StatusBar>>().unwrap().child_mut::<Clock>().unwrap().ticks += 1;
                let rendered = render(&main, cx);
                (main, rendered)
            })
            .join()
            .expect("the other thread finished")
    });
    assert_eq!(there, "main* 3x4 resizes=2 status[clock]");
    assert_eq!(render(&main, cx), "main* 3x4 resizes=2 status[clock]");
    assert_eq!(main.child::<Scope<StatusBar>>().unwrap().child::<Clock>().unwrap().ticks, 1);
}

/// Pending once, then ready.
struct YieldOnce(bool);
impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) { Poll::Ready(()) } else { Poll::Pending }
    }
}

/// D2. What a work-stealing executor asks for (the axum adapter of plans/tracking.md): a task is
/// a `Send` future, and a scope that lives across an await is part of it. Here the future is
/// `Send`, so the task may resume on another thread with the scope in it.
#[test]
fn d2_a_scope_held_across_an_await_keeps_the_future_send() {
    let registry: &'static Registry = Box::leak(Box::new(registry()));
    let task = assert_send(async move {
        let cx = registry.cx();
        let mut request = window(cx, "request");
        YieldOnce(false).await;
        resize(&mut request, cx, 9, 9);
        render(&request, cx)
    });
    // Poll it once here and finish it on another thread, as a work-stealing executor may.
    let mut task = Box::pin(task);
    assert!(task.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    let rendered = thread::spawn(move || {
        let mut task = pin!(task);
        match task.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(rendered) => rendered,
            Poll::Pending => unreachable!("ready on the second poll"),
        }
    })
    .join()
    .unwrap();
    assert_eq!(rendered, "request* 9x9 resizes=1 status[clock]");
}

/// D3. One scope used by several threads at the same time, the case the plan wants to avoid:
/// with a `Send` scope it needs nothing of di, only a lock around the scope. Shared events
/// without the lock would need `Sync` children (fixture `sendable_scope_shared_without_lock`).
#[test]
fn d3_one_scope_behind_a_lock_serves_several_threads() {
    let registry = registry();
    let registry = &registry;
    let shared = Arc::new(Mutex::new(window(registry.cx(), "shared")));
    thread::scope(|threads| {
        for _ in 0..4 {
            let shared = Arc::clone(&shared);
            threads.spawn(move || {
                for _ in 0..100 {
                    resize(&mut shared.lock().unwrap(), registry.cx(), 5, 5);
                }
            });
        }
    });
    let window = shared.lock().unwrap();
    assert_eq!(render(&window, registry.cx()), "shared* 5x5 resizes=400 status[clock]");
}
