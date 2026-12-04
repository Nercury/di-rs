//! What the crate docs state under "Costs" about `examples/editor.rs`, counted on the example
//! itself: the file is compiled into this probe as a module, the way `tests/scenario.rs` of the
//! crate does it.
//!
//! - "The editor example with its log switched off ...: 5 allocations and 221 bytes, of which 2
//!   and 101 are what the mods would allocate without `di`"
//! - "Registering the example's four mods and locking: 14 allocations and 1128 bytes, once."
//!
//! Counts are exact, so this prints `OK` or `DEFECT` for each. The research scenario, which the
//! harness measures, differs from the example in one field: its `Clock` has a `ticks: u64`,
//! which makes its node 32 bytes instead of 24 and the create 229 bytes instead of 221.

// The example's `main` and what only it uses are not called from here. `rustfmt::skip`: the file
// belongs to the crate under test, and rustfmt would otherwise rewrite it in the style of this
// workspace whenever this workspace is formatted.
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../../../../../examples/editor.rs"]
mod editor;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use di::{Builder, Scope};
use editor::editor_core::{Window, WindowOps};
use editor::mod_clock::Clock;
use editor::mod_logger::Logger;
use editor::mod_statusbar::StatusBar;
use editor::{mod_clock, mod_logger, mod_statusbar, mod_theme};

static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static LAST: [AtomicUsize; 32] = [const { AtomicUsize::new(0) }; 32];

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let index = ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size(), Relaxed);
        LAST[index % LAST.len()].store(layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        FREES.fetch_add(1, Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(new_size.saturating_sub(layout.size()), Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Allocations (alloc plus realloc calls), frees and bytes of `f`, and the sizes in order.
fn counted<R>(f: impl FnOnce() -> R) -> (R, usize, usize, usize, Vec<usize>) {
    let before = (ALLOCS.load(Relaxed), REALLOCS.load(Relaxed), FREES.load(Relaxed), BYTES.load(Relaxed));
    let result = f();
    let after = (ALLOCS.load(Relaxed), REALLOCS.load(Relaxed), FREES.load(Relaxed), BYTES.load(Relaxed));
    let made = after.0 - before.0;
    let sizes = (0..made.min(LAST.len())).map(|i| LAST[(before.0 + i) % LAST.len()].load(Relaxed)).collect();
    (result, made + after.1 - before.1, after.2 - before.2, after.3 - before.3, sizes)
}

fn verdict(ok: bool) -> &'static str {
    if ok { "OK" } else { "DEFECT" }
}

fn main() {
    // Registering the four mods of the example, their logs switched off, and locking.
    let (registry, allocs, frees, bytes, sizes) = counted(|| {
        let mut builder = Builder::new();
        mod_theme::register(&mut builder);
        mod_logger::register(&mut builder, None);
        mod_statusbar::register(&mut builder, None);
        mod_clock::register(&mut builder, None);
        builder.build()
    });
    println!(
        "PROBE crate example-registration {}: the docs state 14 allocations and 1128 bytes; counted {allocs} allocations, {bytes} bytes, sizes {sizes:?}; {frees} frees: the first block of the tables when they grew, and the map of what is attached when the builder locked",
        verdict((allocs, bytes) == (14, 1128))
    );

    // One window created and dropped; the title is allocated before, as the docs count it.
    let cx = registry.cx();
    let window = Window::new(String::from("main"));
    let (scope, allocs, _, bytes, sizes) = counted(|| cx.create(window));
    let children = Scope::child_count(&scope);
    let render = scope.render(cx);
    let (_, _, frees, _, _) = counted(|| drop(scope));
    println!(
        "PROBE crate example-create {}: the docs state 5 allocations and 221 bytes; counted {allocs} allocations of {sizes:?} = {bytes} bytes, {children} children, `{render}`; the drop frees {frees} (one is the title)",
        verdict((allocs, bytes) == (5, 221) && frees == 6)
    );

    // What the mods allocate themselves: the same values built by hand, without di.
    let (by_hand, allocs, _, bytes, sizes) = counted(|| {
        let mut segments: Vec<String> = Vec::new();
        segments.push("clock".to_string());
        segments
    });
    drop(by_hand);
    println!(
        "PROBE crate example-by-hand {}: the docs state 2 allocations and 101 bytes of the mods' own; a status bar's segments with the clock's segment: {allocs} allocations of {sizes:?} = {bytes} bytes",
        verdict((allocs, bytes) == (2, 101))
    );
    println!(
        "PROBE crate example-sizes: Window {} B, Scope<Window> {} B, Logger {} B, StatusBar {} B, Scope<StatusBar> {} B, Clock {} B; nodes are these plus 16: {} + {} + {} = {} B of the 221",
        size_of::<Window>(),
        size_of::<Scope<Window>>(),
        size_of::<Logger>(),
        size_of::<StatusBar>(),
        size_of::<Scope<StatusBar>>(),
        size_of::<Clock>(),
        size_of::<Logger>() + 16,
        size_of::<Scope<StatusBar>>() + 16,
        size_of::<Clock>() + 16,
        size_of::<Logger>() + size_of::<Scope<StatusBar>>() + size_of::<Clock>() + 48,
    );
}
