//! # crate-probes
//!
//! Async-trait workarounds that need crates.io dependencies, checked on stable 1.100 with
//! trait-variant 0.1.3 and dynosaur 0.3.1. Companion of the `language-probes` runner, whose
//! single-file probes cannot use dependencies.
//!
//! Run from the build directory (`research/language-probes`):
//!
//! `cargo +stable run -p crate-probes`
//!
//! Prints one `PASS`/`FAIL` line per check and exits non-zero on any failure:
//!
//! 1. `trait_variant_send`: `#[trait_variant::make(SendHandler: Send)]` on a trait with
//!    `async fn` generates `SendHandler`, whose methods return `impl Future + Send`, plus a
//!    blanket `impl<T: SendHandler> Handler for T`. Generic code bounded by `SendHandler` can
//!    require `Send` futures on stable, the gap shown by the `a_afit_send_unprovable` probe.
//!    Non-`Send` types can still implement the local `Handler` directly. With both traits in
//!    scope, a method call on a concrete type is ambiguous (E0034, reproduced without the crate
//!    by the `a_trait_variant_ambiguity` probe), so concrete calls below name the trait.
//! 2. `dynosaur_local`: `#[dynosaur::dynosaur(DynHandler = dyn(box) Handler)]` generates a
//!    `DynHandler` struct usable where `dyn Handler` is rejected (`b_dyn_async_fn_trait`), so a
//!    registry can hold `Box<DynHandler<'static>>` of different implementations, including
//!    non-`Send` ones.
//! 3. `dynosaur_send`: the same for the `Send` variant (`DynSendHandler`); the boxed handle
//!    moves to another thread and its call futures are `Send`.
//! 4. `allocations`: static dispatch through the trait allocates nothing per call; a call
//!    through `DynHandler` allocates exactly once (the boxed future), measured with a counting
//!    global allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

// Measurement scaffolding: forwards to the system allocator and counts allocations, so check 4
// can report how many heap allocations one call performs.
struct CountingAlloc;
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn count_allocations<R>(f: impl FnOnce() -> R) -> (R, usize) {
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let result = f();
    (result, ALLOCATIONS.load(Ordering::Relaxed) - before)
}

/// Minimal executor for futures that never wait on I/O.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

// `trait_variant::make` must come first; dynosaur needs `bridge(dyn)` when combined with it.
#[trait_variant::make(SendHandler: Send)]
#[dynosaur::dynosaur(DynHandler = dyn(box) Handler, bridge(dyn))]
#[dynosaur::dynosaur(DynSendHandler = dyn(box) SendHandler, bridge(dyn))]
trait Handler {
    async fn handle(&self, input: u32) -> u32;
}

struct Doubler;

impl SendHandler for Doubler {
    async fn handle(&self, input: u32) -> u32 {
        input * 2
    }
}

struct Offset(u32);

impl SendHandler for Offset {
    async fn handle(&self, input: u32) -> u32 {
        input + self.0
    }
}

/// Not `Send` (holds an `Rc`), so it implements only the local trait.
struct LocalOnly(Rc<u32>);

impl Handler for LocalOnly {
    async fn handle(&self, input: u32) -> u32 {
        input + *self.0
    }
}

fn require_send<T: Send>(value: T) -> T {
    value
}

/// Compiles only because `SendHandler::handle` futures are declared `Send`.
async fn call_spawnable<H: SendHandler + Sync>(handler: &H, input: u32) -> u32 {
    require_send(handler.handle(input)).await
}

/// Static dispatch through the local trait, reachable for `SendHandler` types via the blanket impl.
async fn call_local<H: Handler>(handler: &H, input: u32) -> u32 {
    handler.handle(input).await
}

fn check(name: &str, passed: bool, detail: String) -> bool {
    println!("{} {name}: {detail}", if passed { "PASS" } else { "FAIL" });
    passed
}

fn main() {
    let mut all = true;

    let spawnable = block_on(call_spawnable(&Doubler, 21));
    let local = (block_on(call_local(&Doubler, 21)), block_on(call_local(&LocalOnly(Rc::new(1)), 41)));
    all &= check(
        "trait_variant_send",
        spawnable == 42 && local == (42, 42),
        format!("SendHandler future required Send -> {spawnable}; blanket Handler impl -> {}; LocalOnly via Handler -> {}", local.0, local.1),
    );

    let registry: Vec<Box<DynHandler<'static>>> = vec![
        DynHandler::new_box(Doubler),
        DynHandler::new_box(Offset(1)),
        DynHandler::new_box(LocalOnly(Rc::new(100))),
    ];
    let results: Vec<u32> = registry.iter().map(|handler| block_on(handler.handle(10))).collect();
    all &= check(
        "dynosaur_local",
        results == [20, 11, 110],
        format!("Vec<Box<DynHandler<'static>>> (Doubler, Offset, non-Send LocalOnly) handle(10) -> {results:?}"),
    );

    let send_registry: Vec<Box<DynSendHandler<'static>>> =
        vec![DynSendHandler::new_box(Doubler), DynSendHandler::new_box(Offset(5))];
    let moved = std::thread::spawn(move || {
        let call = |handler: &Box<DynSendHandler<'static>>| block_on(require_send(SendHandler::handle(&**handler, 10)));
        send_registry.iter().map(call).collect::<Vec<u32>>()
    })
    .join()
    .expect("worker thread");
    all &= check(
        "dynosaur_send",
        moved == [20, 15],
        format!("Vec<Box<DynSendHandler<'static>>> moved to another thread, Send futures -> {moved:?}"),
    );

    let (static_value, static_allocs) = count_allocations(|| block_on(SendHandler::handle(&Doubler, 4)));
    let (dyn_value, dyn_allocs) = count_allocations(|| block_on(registry[0].handle(4)));
    all &= check(
        "allocations",
        (static_value, dyn_value, static_allocs, dyn_allocs) == (8, 8, 0, 1),
        format!("per call: static dispatch = {static_allocs}, DynHandler dispatch = {dyn_allocs}"),
    );

    if !all {
        std::process::exit(1);
    }
}
