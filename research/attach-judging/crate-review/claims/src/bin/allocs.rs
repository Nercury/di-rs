//! The counts and sizes of the section "Costs", which the docs call exact, counted with an
//! allocator that counts. Prints one line per statement: what the docs say and what was counted.
//!
//! The editor is `examples/editor.rs` of the crate, compiled in as a module, "with its log
//! switched off": every registration gets `None`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use di::{Builder, Scope};

// `rustfmt::skip`: formatting this probe must not reach into the file of the crate under test.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../../../../../examples/editor.rs"]
mod editor;

struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static REALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(new_size, Ordering::Relaxed);
        LIVE.fetch_add(new_size, Ordering::Relaxed);
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[derive(Clone, Copy, Debug)]
struct Counts {
    allocations: usize,
    reallocations: usize,
    /// The sum of the sizes asked for, reallocations included.
    bytes: usize,
    /// What is still allocated.
    live: usize,
}

fn now() -> Counts {
    Counts {
        allocations: ALLOCATIONS.load(Ordering::Relaxed),
        reallocations: REALLOCATIONS.load(Ordering::Relaxed),
        bytes: BYTES.load(Ordering::Relaxed),
        live: LIVE.load(Ordering::Relaxed),
    }
}

/// What `f` allocated, and what it returned (still alive while the live bytes are read).
fn counted<R>(f: impl FnOnce() -> R) -> (Counts, R) {
    let before = now();
    let result = f();
    let after = now();
    let counts = Counts {
        allocations: after.allocations - before.allocations,
        reallocations: after.reallocations - before.reallocations,
        bytes: after.bytes - before.bytes,
        live: after.live.wrapping_sub(before.live),
    };
    (counts, result)
}

fn report(docs: &str, counts: Counts) {
    println!(
        "{docs}\n    counted: {} allocations, {} reallocations, {} bytes asked for, {} bytes live",
        counts.allocations, counts.reallocations, counts.bytes, counts.live
    );
}

struct Zero;

fn main() {
    println!(
        "docs: \"A scope is the parent plus 16 bytes.\"\n    size_of::<Scope<u64>>() = {}, \
         size_of::<Scope<[u8; 48]>>() = {}, size_of::<Scope<()>>() = {}",
        size_of::<Scope<u64>>(),
        size_of::<Scope<[u8; 48]>>(),
        size_of::<Scope<()>>()
    );

    let mut builder = Builder::new();
    builder.attach(|_, n: &mut u16| *n += 1);
    builder.attach(|_, _: &mut u32| 7u64);
    builder.attach(|_, _: &mut i32| Zero);
    builder.attach(|_, _: &mut i64| None::<Box<u8>>);
    let registry = builder.build();
    let cx = registry.cx();

    let (counts, scope) = counted(|| cx.create(1u8));
    report(
        "docs: a parent whose type has no mods: \"Neither allocates and nothing is stored.\"",
        counts,
    );
    drop(scope);
    let (counts, scope) = counted(|| cx.create(1u16));
    report(
        "docs: a patch: \"Neither allocates and nothing is stored.\"",
        counts,
    );
    drop(scope);
    let (counts, scope) = counted(|| cx.create(1u32));
    report(
        "docs: \"A child: its constructor and one allocation, which holds the child and the link \
         to the next one (16 bytes).\" [a u64 child: 8 + 16]",
        counts,
    );
    drop(scope);
    let (counts, scope) = counted(|| cx.create(1i32));
    report(
        "docs: \"A zero-sized child takes that allocation too\"",
        counts,
    );
    drop(scope);
    let (counts, scope) = counted(|| cx.create(1i64));
    report(
        "docs: \"and so does a child that is an `Option` and `None`.\" [Option<Box<u8>>: 8 + 16]",
        counts,
    );
    drop(scope);

    // The editor example, log switched off.
    use editor::editor_core::Window;
    use editor::{mod_clock, mod_logger, mod_statusbar, mod_theme};
    let (counts, registry) = counted(|| {
        let mut builder = Builder::new();
        mod_theme::register(&mut builder);
        mod_logger::register(&mut builder, None);
        mod_statusbar::register(&mut builder, None);
        mod_clock::register(&mut builder, None);
        builder.build()
    });
    report(
        "docs: \"Registering the example's four mods and locking: 14 allocations and 1128 bytes, \
         once.\"",
        counts,
    );
    let cx = registry.cx();
    let (window_counts, window) = counted(|| Window::new("main"));
    let (counts, scope) = counted(|| cx.create(window));
    report(
        "docs: \"The editor example with its log switched off ...: 5 allocations and 221 bytes, \
         of which 2 and 101 are what the mods would allocate without `di`\" [the create alone]",
        counts,
    );
    report("    [the window itself, before the create]", window_counts);
    drop(scope);
}
