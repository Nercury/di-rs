//! Check 5: heap allocations per `create_dependencies` call and scope sizes for the 2015 PoC
//! (`poc2015::original`), its thread-safe variant (`poc2015::send`) and the two `Sync` wrappers of
//! check 4: the baseline for later pay-only-for-what-you-use work.
//!
//! Run: `cargo +stable run --release -p alloc-baseline` (the counts are the same in debug builds).
//!
//! A counting `#[global_allocator]` wraps the system allocator. Each scenario snapshots the counters
//! around one `create_dependencies` call (and around dropping the result), on one thread, with
//! nothing else running, so the deltas are exact. Each scenario is also compared with a cost model:
//! one `Vec` buffer per scope that has at least one child, plus one `Box` per non-zero-sized child.

#![deny(unsafe_code)]

use std::any::Any;
use std::hint::black_box;
use std::mem::size_of;
use std::sync::Mutex;

use poc2015::sync_via_mutex::MutexScope;
use poc2015::sync_via_wrapper::WrapperScope;
use poc2015::{original, send};

// Measurement scaffolding, the only `unsafe` in this build: `GlobalAlloc` is an unsafe trait, so
// counting allocations means implementing it. Every method forwards to `System` unchanged and only
// bumps relaxed atomic counters; nothing else in the build depends on this module.
#[allow(unsafe_code)]
mod counting {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    static ALLOCS: AtomicUsize = AtomicUsize::new(0);
    static REALLOCS: AtomicUsize = AtomicUsize::new(0);
    static FREES: AtomicUsize = AtomicUsize::new(0);
    static BYTES: AtomicUsize = AtomicUsize::new(0);

    pub struct Counting;

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
            unsafe { System.alloc(layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            REALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(new_size.saturating_sub(layout.size()), Relaxed);
            unsafe { System.realloc(ptr, layout, new_size) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            FREES.fetch_add(1, Relaxed);
            unsafe { System.dealloc(ptr, layout) }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Counts {
        pub allocs: usize,
        pub reallocs: usize,
        pub frees: usize,
        pub bytes: usize,
    }

    pub fn snapshot() -> Counts {
        Counts { allocs: ALLOCS.load(Relaxed), reallocs: REALLOCS.load(Relaxed), frees: FREES.load(Relaxed), bytes: BYTES.load(Relaxed) }
    }

    pub fn since(before: Counts) -> Counts {
        let now = snapshot();
        Counts {
            allocs: now.allocs - before.allocs,
            reallocs: now.reallocs - before.reallocs,
            frees: now.frees - before.frees,
            bytes: now.bytes - before.bytes,
        }
    }
}

#[global_allocator]
static ALLOCATOR: counting::Counting = counting::Counting;

use counting::Counts;

fn measure<R>(f: impl FnOnce() -> R) -> (R, Counts) {
    let before = counting::snapshot();
    let result = black_box(f());
    (result, counting::since(before))
}

// Parent, intermediate and leaf types of the scenarios; children are 8 bytes unless zero-sized.
struct Parent(#[allow(dead_code)] u64);
struct Mid(#[allow(dead_code)] u64);
struct Child(#[allow(dead_code)] u64);
struct ZeroSized;
struct Other<const N: usize>;

struct Scenario {
    name: &'static str,
    /// Allocations the cost model predicts.
    model_allocs: usize,
}

const SCENARIOS: [Scenario; 6] = [
    Scenario { name: "no-constructors-registered", model_allocs: 0 },
    Scenario { name: "only-other-types-registered", model_allocs: 0 },
    Scenario { name: "1-zero-sized-child", model_allocs: 1 },
    Scenario { name: "1-child", model_allocs: 2 },
    Scenario { name: "3-children", model_allocs: 4 },
    Scenario { name: "2-level-chain", model_allocs: 4 },
];

// The registration code is identical for both registries except for the module, so a macro
// produces one registry per scenario for either of them.
macro_rules! registries {
    ($module:ident) => {{
        use $module::{Dependencies, WithAll};
        let mut others = Dependencies::new();
        others.on_one(|_, _: &Other<1>| Child(1));
        others.on_one(|_, _: &Other<2>| Child(2));
        others.on_one(|_, _: &Other<3>| Child(3));
        others.on_one(|_, _: &Other<4>| Child(4));
        let mut zst = Dependencies::new();
        zst.on_one(|_, _: &Parent| ZeroSized);
        let mut one = Dependencies::new();
        one.on_one(|_, _: &Parent| Child(1));
        let mut three = Dependencies::new();
        three.on_one(|_, _: &Parent| Child(1));
        three.on_one(|_, _: &Parent| Child(2));
        three.on_one(|_, _: &Parent| Child(3));
        let mut chain = Dependencies::new();
        chain.on_one(|deps, parent: &Parent| Mid(parent.0).with_all(deps));
        chain.on_one(|_, _: &Mid| Child(1));
        [Dependencies::new(), others, zst, one, three, chain]
    }};
}

struct Report {
    failures: usize,
}

impl Report {
    fn line(&mut self, id: String, create: Counts, drop: Counts, model_allocs: usize) {
        let pass = create.allocs == model_allocs && create.reallocs == 0 && drop.frees == create.allocs;
        if !pass {
            self.failures += 1;
        }
        println!(
            "{} check5/{id}: create allocs={} bytes={} reallocs={}; drop frees={} (model: {model_allocs} allocs)",
            if pass { "PASS" } else { "FAIL" },
            create.allocs,
            create.bytes,
            create.reallocs,
            drop.frees,
        );
    }
}

fn main() {
    let mut report = Report { failures: 0 };

    let (boxed, calibration) = measure(|| Box::new(7u64));
    drop(boxed);
    println!("RESULT check5/calibration: Box::new(7u64) allocs={} bytes={}", calibration.allocs, calibration.bytes);

    let original_registries = registries!(original);
    for (scenario, deps) in SCENARIOS.iter().zip(&original_registries) {
        let (scope, create) = measure(|| deps.create_dependencies(Parent(1)));
        let ((), drop_counts) = measure(|| drop(scope));
        report.line(format!("original/{}", scenario.name), create, drop_counts, scenario.model_allocs);
    }

    let send_registries = registries!(send);
    for (scenario, deps) in SCENARIOS.iter().zip(&send_registries) {
        let (scope, create) = measure(|| deps.create_dependencies(Parent(1)));
        let ((), drop_counts) = measure(|| drop(scope));
        report.line(format!("send/{}", scenario.name), create, drop_counts, scenario.model_allocs);

        let (scope, create) = measure(|| MutexScope::from(deps.create_dependencies(Parent(1))));
        let ((), drop_counts) = measure(|| drop(scope));
        report.line(format!("send+mutex/{}", scenario.name), create, drop_counts, scenario.model_allocs);

        let (scope, create) = measure(|| WrapperScope::from(deps.create_dependencies(Parent(1))));
        let ((), drop_counts) = measure(|| drop(scope));
        report.line(format!("send+sync-wrapper/{}", scenario.name), create, drop_counts, scenario.model_allocs);
    }

    // One-time registration cost, for comparison with the per-create costs above.
    {
        use original::Dependencies;
        let mut deps = Dependencies::new();
        let ((), first) = measure(|| deps.on_one(|_, _: &Parent| Child(1)));
        let ((), second_same_type) = measure(|| deps.on_one(|_, _: &Parent| Child(2)));
        let ((), first_other_type) = measure(|| deps.on_one(|_, _: &Mid| Child(3)));
        let captured = String::from("captured");
        let ((), capturing) = measure(|| deps.on_one(move |_, _: &Mid| captured.len()));
        println!(
            "RESULT check5/registration (original): first on_one allocs={} bytes={}; 2nd for same type allocs={} reallocs={}; first for another type allocs={} reallocs={}; capturing closure allocs={} reallocs={}",
            first.allocs,
            first.bytes,
            second_same_type.allocs,
            second_same_type.reallocs,
            first_other_type.allocs,
            first_other_type.reallocs,
            capturing.allocs,
            capturing.reallocs,
        );
    }

    type Children = Vec<Box<dyn Any + Send>>;
    println!(
        "RESULT check5/size_of original::Scope<T>: T=() {}, T=u8 {}, T=u64 {}, T=String {}, T=[u64; 8] {}",
        size_of::<original::Scope<()>>(),
        size_of::<original::Scope<u8>>(),
        size_of::<original::Scope<u64>>(),
        size_of::<original::Scope<String>>(),
        size_of::<original::Scope<[u64; 8]>>(),
    );
    println!(
        "RESULT check5/size_of T=u64: send::Scope {}, MutexScope {}, WrapperScope {}; Vec<Box<dyn Any + Send>> {}, Mutex<that Vec> {}, Box<dyn Any> {}",
        size_of::<send::Scope<u64>>(),
        size_of::<MutexScope<u64>>(),
        size_of::<WrapperScope<u64>>(),
        size_of::<Children>(),
        size_of::<Mutex<Children>>(),
        size_of::<Box<dyn Any>>(),
    );
    println!(
        "RESULT check5/size_of registries: original::Dependencies {}, send::Dependencies {}",
        size_of::<original::Dependencies>(),
        size_of::<send::Dependencies>(),
    );

    if report.failures > 0 {
        println!("{} check(s) failed", report.failures);
        std::process::exit(1);
    }
}
