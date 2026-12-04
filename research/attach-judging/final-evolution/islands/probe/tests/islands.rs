//! I1 to I3: one locked registry shared by several threads, each with its own scopes, with a mod
//! whose child is not `Send`. I4 to I7: nested islands, a scope on one thread whose mod owns a
//! worker thread that has scopes of its own.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock, Weak};
use std::thread::{self, JoinHandle};

use di::{Builder, Cx, Event, EventMut, Registry, Scope};
use islands_probe::{Counter, Logger, Window, island, register};

fn assert_send_sync<T: Send + Sync>() {}

/// Compiles only if `$type` does NOT implement `$trait`: with the impl there are two candidates
/// for the inferred parameter.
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

// What the ten changed lines give, and what they leave alone.
assert_not!(Scope<Window>: Send);
assert_not!(Scope<Window>: Sync);
assert_not!(Counter: Send);

fn registry() -> Registry {
    let mut builder = Builder::new();
    register(&mut builder);
    builder.build()
}

#[test]
fn i1_the_registry_and_the_context_are_send_and_sync_and_cost_no_bytes() {
    assert_send_sync::<Registry>();
    assert_send_sync::<Cx<'static>>();
    assert_send_sync::<Builder>();
    // The same sizes as the build under test states in its own unit test.
    assert_eq!(size_of::<Cx<'_>>(), 16);
    assert_eq!(size_of::<Scope<()>>(), 16);
    assert_eq!(size_of::<Scope<u64>>(), 24);
    println!(
        "I1 islands: Registry {} B, Cx {} B, Scope<Window> {} B (Window {} B)",
        size_of::<Registry>(),
        size_of::<Cx<'_>>(),
        size_of::<Scope<Window>>(),
        size_of::<Window>()
    );
}

#[test]
fn i2_threads_share_one_registry_by_reference() {
    let registry = registry();
    let registry = &registry;
    let rendered: Vec<String> = thread::scope(|threads| {
        let islands: Vec<_> =
            (0..8).map(|n| threads.spawn(move || island(registry.cx(), &format!("island-{n}"), 1000))).collect();
        islands.into_iter().map(|island| island.join().expect("the island finished")).collect()
    });
    for (n, line) in rendered.iter().enumerate() {
        assert_eq!(*line, format!("island-{n}* rc=1000 resizes=1000"));
    }
}

#[test]
fn i3_the_app_picks_the_pointer_arc_or_static() {
    // In an `Arc`, with threads that outlive the function that built the registry.
    let shared = Arc::new(registry());
    let workers: Vec<JoinHandle<String>> = (0..4)
        .map(|n| {
            let registry = Arc::clone(&shared);
            thread::spawn(move || island(registry.cx(), &format!("arc-{n}"), 10))
        })
        .collect();
    drop(shared);
    for (n, worker) in workers.into_iter().enumerate() {
        assert_eq!(worker.join().unwrap(), format!("arc-{n}* rc=10 resizes=10"));
    }

    // In a static: every thread gets a `Cx<'static>`.
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    let cx: Cx<'static> = REGISTRY.get_or_init(registry).cx();
    let other = thread::spawn(move || island(cx, "static", 3)).join().unwrap();
    assert_eq!(other, "static* rc=3 resizes=3");
    assert_eq!(island(cx, "main", 1), "main* rc=1 resizes=1");
}

// ---- nested islands -----------------------------------------------------------------------------

/// The parent on the main thread.
struct Editor {
    name: &'static str,
}

/// The parent on the worker thread. Its mod keeps `!Send` state, like any island.
struct Document {
    text: String,
}

enum Open {}
impl EventMut for Open {
    type Parent = Editor;
    type Args<'a> = &'a str;
}

enum Indexed {}
impl Event for Indexed {
    type Parent = Editor;
    type Args<'a> = &'a mut Vec<String>;
}

enum Describe {}
impl Event for Describe {
    type Parent = Document;
    type Args<'a> = &'a mut String;
}

/// The child of `Editor` that owns the worker thread. It is created with the editor and joins the
/// worker when the editor's scope drops it.
struct Indexer {
    jobs: Option<Sender<String>>,
    results: Receiver<String>,
    worker: Option<JoinHandle<u32>>,
    asked: u32,
}

impl Drop for Indexer {
    fn drop(&mut self) {
        // Closing the channel ends the worker's loop; its scopes die on its own thread.
        self.jobs.take();
        if let Some(worker) = self.worker.take() {
            let documents = worker.join().expect("the worker finished");
            assert_eq!(documents, self.asked, "the worker created one document scope per job");
        }
    }
}

/// How a constructor reaches the registry for another thread. The `Cx` it is given borrows the
/// registry for the length of the call, so it cannot go to a spawned thread (fixture
/// `worker_from_cx`). The app has to hand the registry over through something `'static`, and it
/// can only do so after `build()`: a cell that is filled late.
type Late = Arc<OnceLock<Weak<Registry>>>;

fn register_nested(builder: &mut Builder, registry: Late) {
    // A mod of the worker's parent type, with a child that never leaves the worker thread.
    builder
        .attach(|_, document: &mut Document| std::rc::Rc::new(document.text.split_whitespace().count()))
        .on::<Describe>(|cx, document, words, out| {
            out.push_str(&format!("{} ({words} words, depth {})", document.text, cx.depth()));
        });

    builder
        .attach(move |cx, _: &mut Editor| {
            assert_eq!(cx.depth(), 1);
            let registry = registry.get().and_then(Weak::upgrade).expect("the app sets the registry after build()");
            let (jobs, inbox) = channel::<String>();
            let (outbox, results) = channel::<String>();
            let worker = thread::spawn(move || {
                // A new island on a new stack: its nesting depth starts at zero again.
                let cx = registry.cx();
                let mut documents = 0;
                for text in inbox {
                    let document = cx.create(Document { text });
                    documents += 1;
                    let mut line = String::new();
                    document.emit::<Describe>(cx, &mut &mut line);
                    if outbox.send(line).is_err() {
                        break;
                    }
                }
                documents
            });
            Indexer { jobs: Some(jobs), results, worker: Some(worker), asked: 0 }
        })
        .on_mut::<Open>(|_, _, indexer, text| {
            indexer.asked += 1;
            indexer.jobs.as_ref().expect("open until dropped").send(text.to_string()).expect("the worker runs");
        })
        .on::<Indexed>(|_, editor, indexer, lines| {
            for _ in lines.len() as u32..indexer.asked {
                lines.push(format!("{}: {}", editor.name, indexer.results.recv().expect("the worker answers")));
            }
        });
}

#[test]
fn i4_a_mod_on_the_main_thread_owns_a_worker_thread_with_its_own_scopes() {
    let late = Late::default();
    let mut builder = Builder::new();
    register_nested(&mut builder, late.clone());
    let registry = Arc::new(builder.build());
    late.set(Arc::downgrade(&registry)).expect("set once");

    let cx = registry.cx();
    let mut editor = cx.create(Editor { name: "main" });
    editor.emit_mut::<Open>(cx, &mut "one two three");
    editor.emit_mut::<Open>(cx, &mut "four");
    let mut lines = Vec::new();
    editor.emit::<Indexed>(cx, &mut &mut lines);
    println!("I4 islands: {lines:?}");
    assert_eq!(lines, ["main: one two three (3 words, depth 1)", "main: four (1 words, depth 1)"]);
    // Dropping the editor's scope drops the indexer, which joins the worker.
    drop(editor);
}

/// What tells whether the registry was dropped: a registered closure owns it.
struct Witness(Arc<AtomicBool>);
impl Drop for Witness {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// I5. The trap in handing the registry to its own constructors. A strong handle captured by a
/// registered closure makes the registry own itself: it is never dropped. The cell has to hold a
/// `Weak`, or the registry has to be leaked on purpose.
#[test]
fn i5_a_strong_handle_in_a_registered_closure_keeps_the_registry_alive_forever() {
    fn registry_dropped(strong: bool) -> bool {
        let dropped = Arc::new(AtomicBool::new(false));
        let witness = Witness(dropped.clone());
        let strong_cell: Arc<OnceLock<Arc<Registry>>> = Arc::default();
        let weak_cell: Late = Late::default();

        let mut builder = Builder::new();
        let (for_strong, for_weak) = (strong_cell.clone(), weak_cell.clone());
        builder.attach(move |_, _: &mut Editor| {
            let _ = &witness;
            let registry = if strong { for_strong.get().cloned() } else { for_weak.get().and_then(Weak::upgrade) };
            assert!(registry.is_some());
        });
        let registry = Arc::new(builder.build());
        if strong {
            strong_cell.set(registry.clone()).ok().expect("set once");
        } else {
            weak_cell.set(Arc::downgrade(&registry)).expect("set once");
        }
        drop(registry.cx().create(Editor { name: "probe" }));
        drop(registry);
        dropped.load(Ordering::SeqCst)
    }
    let (with_weak, with_strong) = (registry_dropped(false), registry_dropped(true));
    println!("I5 islands: registry dropped with a weak handle: {with_weak}; with a strong handle: {with_strong}");
    assert!(with_weak);
    assert!(!with_strong, "an Arc cycle: registry -> closure -> cell -> registry");
}

/// I6. The depth guard counts along a `Cx`, and a `Cx` does not cross to another thread: every
/// island starts at depth zero. A mod whose worker creates the mod's own parent type again nests
/// threads instead of stack frames, and `Builder::max_depth` never sees it.
#[test]
fn i6_the_depth_guard_does_not_span_islands() {
    struct Spawner {
        level: u32,
    }
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    static DEEPEST: AtomicU32 = AtomicU32::new(0);
    static DEPTHS_SEEN: AtomicU32 = AtomicU32::new(0);

    let mut builder = Builder::new();
    builder.max_depth(4);
    builder.attach(|cx, spawner: &mut Spawner| {
        DEPTHS_SEEN.fetch_max(cx.depth(), Ordering::SeqCst);
        DEEPEST.fetch_max(spawner.level, Ordering::SeqCst);
        let level = spawner.level + 1;
        // Stops at 40 only because this test says so; the limit of 4 never fires.
        (level <= 40).then(|| {
            thread::spawn(move || drop(REGISTRY.get().expect("built").cx().create(Spawner { level })))
                .join()
                .expect("the nested island finished")
        })
    });
    let registry = REGISTRY.get_or_init(|| builder.build());
    drop(registry.cx().create(Spawner { level: 0 }));
    println!(
        "I6 islands: max_depth 4; {} islands nested inside each other, deepest Cx depth seen {}",
        DEEPEST.load(Ordering::SeqCst) + 1,
        DEPTHS_SEEN.load(Ordering::SeqCst)
    );
    assert_eq!(DEEPEST.load(Ordering::SeqCst), 40);
    assert_eq!(DEPTHS_SEEN.load(Ordering::SeqCst), 1);
}

/// I7. Hooks run on whichever thread emits, with that thread's children. One registry, two
/// islands, each with its own counter: nothing is shared but the code.
#[test]
fn i7_hooks_use_the_children_of_the_island_that_emits() {
    let registry = registry();
    let registry = &registry;
    thread::scope(|threads| {
        let other = threads.spawn(move || {
            let cx = registry.cx();
            let mut window = cx.create(Window::new("other"));
            for _ in 0..7 {
                window.emit_mut::<islands_probe::Resized>(cx, &mut (1, 1));
            }
            (window.child::<Logger>().unwrap().resizes, window.child::<Counter>().unwrap().resizes.get())
        });
        let cx = registry.cx();
        let mut window = cx.create(Window::new("main"));
        window.emit_mut::<islands_probe::Resized>(cx, &mut (1, 1));
        assert_eq!(window.child::<Logger>().unwrap().resizes, 1);
        assert_eq!(other.join().unwrap(), (7, 7));
    });
}
