//! Decision 1 at run time: one locked registry, shared by eight threads, each of which creates,
//! emits on and drops scopes of its own whose children hold an `Rc`.
//!
//! What must not compile (a scope that leaves its thread, a registered closure that captures an
//! `Rc`) is in `../fixtures`. What is asserted about types here is asserted when this file
//! compiles: the positive bounds by a function that asks for them, the negative ones by a call
//! that is ambiguous as soon as the bound holds.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Barrier, LazyLock, Mutex, Once};
use std::thread::{self, ThreadId};

use di::{Attached, Builder, Children, Cx, Event, EventMut, Registry, Scope};

const THREADS: usize = 8;

// ------------------------------------------------------------------ what the types promise
fn assert_send_sync<T: ?Sized + Send + Sync>() {}

/// Implemented once for every type and a second time for every `Send` type: naming the method
/// without saying which impl is meant compiles only for a type that is not `Send`.
trait NotSend<Marker> {
    fn not_send() {}
}
impl<T: ?Sized> NotSend<()> for T {}
impl<T: ?Sized + Send> NotSend<u8> for T {}

/// The same for `Sync`.
trait NotSync<Marker> {
    fn not_sync() {}
}
impl<T: ?Sized> NotSync<()> for T {}
impl<T: ?Sized + Sync> NotSync<u8> for T {}

macro_rules! assert_neither_send_nor_sync {
    ($($type:ty),+ $(,)?) => {
        $(
            let _ = <$type as NotSend<_>>::not_send;
            let _ = <$type as NotSync<_>>::not_sync;
        )+
    };
}

#[test]
fn the_registry_is_shared_and_a_scope_is_not_whatever_its_parent_is() {
    struct Plain(#[allow(dead_code)] u64);

    // The create phase is `Send + Sync`, and so is the registration phase.
    assert_send_sync::<Registry>();
    assert_send_sync::<Cx<'_>>();
    assert_send_sync::<Cx<'static>>();
    assert_send_sync::<Builder>();
    // The handle of a mod says nothing about its parent or child type: both may hold an `Rc`.
    assert_send_sync::<Attached<'_, Rc<u8>, Rc<u8>>>();

    // A scope is neither, for a parent that is both: plain data, a unit, an atomic, an `Arc`.
    assert_send_sync::<(Plain, (), AtomicU32, Arc<Mutex<Vec<String>>>)>();
    assert_neither_send_nor_sync!(
        Scope<Plain>,
        Scope<()>,
        Scope<AtomicU32>,
        Scope<Arc<Mutex<Vec<String>>>>,
        Scope<Scope<Plain>>,
        Box<Scope<Plain>>,
        Option<Scope<Plain>>,
        Children<'static>,
    );
    // So a reference to one does not cross either.
    let _ = <&Scope<Plain> as NotSend<_>>::not_send;
    let _ = <&mut Scope<Plain> as NotSend<_>>::not_send;
    // A mutex makes what it guards `Sync` only if it is `Send`: a scope in a mutex stays put.
    assert_neither_send_nor_sync!(Mutex<Scope<Plain>>, Arc<Mutex<Scope<Plain>>>);
}

/// Keeps the panics this file expects off the output: the ones whose message starts with one
/// of `EXPECTED`. The hook is one per process and the tests run at once, so it is installed
/// once and stays; every other panic is reported as before.
fn silence_expected_panics() {
    const EXPECTED: [&str; 2] = ["the fuse of ", "di: creating `islands::"];
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let payload = info.payload();
            let message =
                payload.downcast_ref::<String>().map(String::as_str).or(payload.downcast_ref::<&str>().copied());
            if !message.is_some_and(|message| EXPECTED.iter().any(|expected| message.starts_with(expected))) {
                default(info);
            }
        }));
    });
}

// ------------------------------------------------------------------ the mods of this file
struct Window {
    title: String,
    size: (u32, u32),
    /// Makes the constructor of [`Fuse`] panic.
    faulty: bool,
}

impl Window {
    fn new(title: impl Into<String>) -> Window {
        Window { title: title.into(), size: (800, 600), faulty: false }
    }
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

/// Asks every hook for the thread it runs on.
enum WhereAmI {}
impl Event for WhereAmI {
    type Parent = Window;
    type Args<'a> = Vec<ThreadId>;
}

/// A child that is neither `Send` nor `Sync`: an `Rc` that it shares with whoever asks, a
/// `RefCell`, and the thread it was built on.
struct Counter {
    resizes: Rc<Cell<u32>>,
    history: RefCell<Vec<(u32, u32)>>,
    built_on: ThreadId,
}

/// A child that tells the census when its window dies.
struct Resident(Arc<Census>);

impl Drop for Resident {
    fn drop(&mut self) {
        self.0.closed.fetch_add(1, Relaxed);
    }
}

/// The child of a constructor that fails for a faulty window.
struct Fuse;

/// What the registered closures share between all threads.
#[derive(Default)]
struct Census {
    opened: AtomicUsize,
    closed: AtomicUsize,
    failed: AtomicUsize,
}

impl Census {
    fn counts(&self) -> (usize, usize, usize) {
        (self.opened.load(Relaxed), self.closed.load(Relaxed), self.failed.load(Relaxed))
    }
}

fn registry(census: &Arc<Census>) -> Registry {
    let mut builder = Builder::new();
    builder.attach(|_, window: &mut Window| window.title.push('*'));
    builder
        .attach(|_, _: &mut Window| Counter {
            resizes: Rc::new(Cell::new(0)),
            history: RefCell::new(Vec::new()),
            built_on: thread::current().id(),
        })
        .on_mut::<Resized>(|_, _, counter, size| {
            counter.resizes.set(counter.resizes.get() + 1);
            counter.history.get_mut().push(*size);
        })
        .on::<Render>(|_, _, counter, out| {
            let last = counter.history.borrow().last().copied();
            out.push_str(&format!(" resizes={} last={last:?}", counter.resizes.get()))
        })
        .on::<WhereAmI>(|_, _, counter, threads| threads.extend([counter.built_on, thread::current().id()]));
    builder.attach({
        let census = Arc::clone(census);
        move |_, _: &mut Window| {
            census.opened.fetch_add(1, Relaxed);
            Resident(Arc::clone(&census))
        }
    });
    builder.attach({
        let census = Arc::clone(census);
        move |_, window: &mut Window| {
            if window.faulty {
                census.failed.fetch_add(1, Relaxed);
                panic!("the fuse of {} blew", window.title);
            }
            Fuse
        }
    });
    builder.build()
}

/// What one island does, `windows` times: a window of its own, resized `resizes` times,
/// rendered, asked for its threads, and dropped. Returns the last rendering.
fn island(cx: Cx<'_>, name: &str, windows: u32, resizes: u32) -> String {
    let here = thread::current().id();
    let mut rendered = String::new();
    for _ in 0..windows {
        let mut window = cx.create(Window::new(name));
        for round in 1..=resizes {
            window.size = (round, round);
            cx.emit_mut::<Resized>(&mut window, &mut (round, round));
        }
        // A second handle to the count of the counter of this window, kept on this thread.
        let count = Scope::child::<Counter>(&window).map(|counter| Rc::clone(&counter.resizes)).expect("the counter");
        assert_eq!(Rc::strong_count(&count), 2);
        rendered = window.title.clone();
        cx.emit::<Render>(&window, &mut &mut rendered);
        let mut threads = Vec::new();
        cx.emit::<WhereAmI>(&window, &mut threads);
        assert_eq!(threads, [here, here], "the child was built and its hook runs on the thread of the scope");
        assert_eq!(Scope::child_count(&window), 3);
        drop(window);
        // The counter of the window died with it, here, where it was made.
        assert_eq!((Rc::strong_count(&count), count.get()), (1, resizes));
    }
    rendered
}

#[test]
fn eight_threads_share_one_registry_by_reference() {
    let census = Arc::new(Census::default());
    let registry = registry(&census);
    let (registry, barrier) = (&registry, &Barrier::new(THREADS));
    let rendered: Vec<String> = thread::scope(|threads| {
        let islands: Vec<_> = (0..THREADS)
            .map(|n| {
                threads.spawn(move || {
                    // All threads create at once.
                    barrier.wait();
                    island(registry.cx(), &format!("island-{n}"), 2000, 5)
                })
            })
            .collect();
        islands.into_iter().map(|island| island.join().expect("the island finished")).collect()
    });
    for (n, line) in rendered.iter().enumerate() {
        assert_eq!(*line, format!("island-{n}* resizes=5 last=Some((5, 5))"));
    }
    assert_eq!(census.counts(), (THREADS * 2000, THREADS * 2000, 0));
}

#[test]
fn eight_threads_share_one_registry_through_an_arc() {
    let census = Arc::new(Census::default());
    let shared = Arc::new(registry(&census));
    let barrier = Arc::new(Barrier::new(THREADS));
    let workers: Vec<_> = (0..THREADS)
        .map(|n| {
            let (registry, barrier) = (Arc::clone(&shared), Arc::clone(&barrier));
            thread::spawn(move || {
                barrier.wait();
                island(registry.cx(), &format!("arc-{n}"), 2000, 3)
            })
        })
        .collect();
    // The threads outlive the handle of the thread that built the registry.
    drop(shared);
    for (n, worker) in workers.into_iter().enumerate() {
        assert_eq!(worker.join().expect("the island finished"), format!("arc-{n}* resizes=3 last=Some((3, 3))"));
    }
    assert_eq!(census.counts(), (THREADS * 2000, THREADS * 2000, 0));
}

#[test]
fn a_registry_in_a_static_gives_every_thread_a_static_context() {
    static CENSUS: LazyLock<Arc<Census>> = LazyLock::new(Arc::default);
    static REGISTRY: LazyLock<Registry> = LazyLock::new(|| registry(&CENSUS));
    // `Cx<'static>` is `Copy + Send`: every thread gets its own copy.
    let cx: Cx<'static> = REGISTRY.cx();
    let workers: Vec<_> =
        (0..THREADS).map(|n| thread::spawn(move || island(cx, &format!("static-{n}"), 100, 1))).collect();
    for (n, worker) in workers.into_iter().enumerate() {
        assert_eq!(worker.join().expect("the island finished"), format!("static-{n}* resizes=1 last=Some((1, 1))"));
    }
    assert_eq!(CENSUS.counts(), (THREADS * 100, THREADS * 100, 0));
}

#[test]
fn constructors_that_panic_on_one_thread_leave_the_registry_to_the_others() {
    let census = Arc::new(Census::default());
    let registry = registry(&census);
    let (registry, barrier) = (&registry, &Barrier::new(THREADS));
    const ROUNDS: usize = 2000;
    silence_expected_panics();
    let failures: usize = thread::scope(|threads| {
        let islands: Vec<_> = (0..THREADS)
            .map(|n| {
                threads.spawn(move || {
                    let cx = registry.cx();
                    barrier.wait();
                    if n % 2 == 0 {
                        // Every create of this thread fails in the fourth mod of the window.
                        (0..ROUNDS)
                            .filter(|_| {
                                let faulty = Window { faulty: true, ..Window::new("faulty") };
                                catch_unwind(AssertUnwindSafe(|| cx.create(faulty))).is_err()
                            })
                            .count()
                    } else {
                        island(cx, &format!("sound-{n}"), ROUNDS as u32, 2);
                        0
                    }
                })
            })
            .collect();
        islands.into_iter().map(|island| island.join().expect("the island finished")).sum()
    });
    assert_eq!(failures, THREADS / 2 * ROUNDS);
    // Every window opened a resident, failed or not, and every resident was dropped: by the
    // unwind of its own thread or by the drop of its window.
    assert_eq!(census.counts(), (THREADS * ROUNDS, THREADS * ROUNDS, THREADS / 2 * ROUNDS));
    // Nothing in the registry was changed by any of it.
    assert_eq!(island(registry.cx(), "after", 1, 1), "after* resizes=1 last=Some((1, 1))");
}

#[test]
fn a_constructor_hands_its_context_to_threads_it_starts_and_the_depth_goes_with_it() {
    /// A parent whose mod counts, on scoped threads, how deep a chain of the same parent goes.
    struct Fan {
        left: u32,
    }
    let mut builder = Builder::new();
    builder.max_depth(8);
    builder.attach(|cx, fan: &mut Fan| {
        let left = fan.left;
        if left == 0 {
            return vec![cx.depth()];
        }
        // `Cx` is `Copy + Send`: the threads this constructor starts get the context it was
        // given, not a new one from the registry, so the depth guard counts across them.
        thread::scope(|threads| {
            let below = threads.spawn(move || {
                let scope = cx.create(Fan { left: left - 1 });
                // The scope stays on that thread; what it holds is copied out.
                let mut depths = Scope::child::<Vec<u32>>(&scope).expect("the depths").clone();
                depths.push(cx.depth());
                depths
            });
            below.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    });
    let registry = builder.build();
    let cx = registry.cx();
    let scope = cx.create(Fan { left: 5 });
    assert_eq!(Scope::child::<Vec<u32>>(&scope), Some(&vec![6, 5, 4, 3, 2, 1]));

    // A chain that does not end reaches the limit although every level is on a thread of its own.
    silence_expected_panics();
    let endless = catch_unwind(AssertUnwindSafe(|| cx.create(Fan { left: u32::MAX })));
    let message = endless.err().and_then(|panic| panic.downcast::<String>().ok()).expect("a panic with a message");
    assert!(message.contains("inside 8 nested creates and emits"), "{message}");
}
