//! Async closures (`AsyncFn`/`AsyncFnOnce`, stable since 1.85) work as constructor parameters of
//! a registry, including constructors whose futures borrow the `&Registry` argument to resolve
//! their own dependencies, and `AsyncFnOnce`-only closures that move a resource in. Storing them
//! type-erased needs one boxed future per call. The probe counts heap allocations per resolve for
//! each strategy (static call, erased with `Box<dyn Any>` output, erased writing into a
//! caller-owned slot, erased sync constructor, erased `AsyncFnOnce`).
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::alloc::{GlobalAlloc, Layout, System};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

// Measurement scaffolding: forwards to the system allocator and counts allocations, so the probe
// can report how many heap allocations each resolve strategy performs.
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

type BoxFuture<'r, T> = Pin<Box<dyn Future<Output = T> + 'r>>;

/// Dyn-compatible face of a stored async constructor (`dyn AsyncFn` itself is not allowed).
trait ErasedCtor {
    /// Returns the value boxed as `dyn Any`: future box + output box.
    fn construct<'r>(&'r self, registry: &'r Registry) -> BoxFuture<'r, Box<dyn Any>>;
    /// Writes the value into a caller-owned `Option<T>` passed as `dyn Any`: only the future is
    /// boxed.
    fn construct_into<'r>(&'r self, registry: &'r Registry, slot: &'r mut dyn Any) -> BoxFuture<'r, ()>;
}

struct AsyncCtor<F, T> {
    f: F,
    output: PhantomData<fn() -> T>,
}

impl<F, T> ErasedCtor for AsyncCtor<F, T>
where
    F: AsyncFn(&Registry) -> T,
    T: 'static,
{
    fn construct<'r>(&'r self, registry: &'r Registry) -> BoxFuture<'r, Box<dyn Any>> {
        Box::pin(async move { Box::new((self.f)(registry).await) as Box<dyn Any> })
    }

    fn construct_into<'r>(&'r self, registry: &'r Registry, slot: &'r mut dyn Any) -> BoxFuture<'r, ()> {
        Box::pin(async move {
            let value = (self.f)(registry).await;
            *slot.downcast_mut::<Option<T>>().expect("slot type matches key") = Some(value);
        })
    }
}

/// A sync constructor erased the same way; with a slot it needs no allocation at all.
trait ErasedSyncCtor {
    fn construct_into(&self, registry: &Registry, slot: &mut dyn Any);
}

struct SyncCtor<F, T> {
    f: F,
    output: PhantomData<fn() -> T>,
}

impl<F: Fn(&Registry) -> T, T: 'static> ErasedSyncCtor for SyncCtor<F, T> {
    fn construct_into(&self, registry: &Registry, slot: &mut dyn Any) {
        *slot.downcast_mut::<Option<T>>().expect("slot type matches key") = Some((self.f)(registry));
    }
}

/// An `AsyncFnOnce` constructor is consumed by its single call (`self: Box<Self>`).
trait ErasedOnceCtor {
    fn construct(self: Box<Self>, registry: &Registry) -> BoxFuture<'_, Box<dyn Any>>;
}

struct OnceCtor<F, T> {
    f: F,
    output: PhantomData<fn() -> T>,
}

impl<F, T> ErasedOnceCtor for OnceCtor<F, T>
where
    F: AsyncFnOnce(&Registry) -> T + 'static,
    T: 'static,
{
    fn construct(self: Box<Self>, registry: &Registry) -> BoxFuture<'_, Box<dyn Any>> {
        let this = *self;
        Box::pin(async move { Box::new((this.f)(registry).await) as Box<dyn Any> })
    }
}

#[derive(Default)]
struct Registry {
    async_ctors: HashMap<TypeId, Box<dyn ErasedCtor>>,
    sync_ctors: HashMap<TypeId, Box<dyn ErasedSyncCtor>>,
    once_ctors: RefCell<HashMap<TypeId, Box<dyn ErasedOnceCtor>>>,
}

impl Registry {
    fn register<T: 'static>(&mut self, f: impl AsyncFn(&Registry) -> T + 'static) {
        self.async_ctors.insert(TypeId::of::<T>(), Box::new(AsyncCtor { f, output: PhantomData }));
    }

    fn register_sync<T: 'static>(&mut self, f: impl Fn(&Registry) -> T + 'static) {
        self.sync_ctors.insert(TypeId::of::<T>(), Box::new(SyncCtor { f, output: PhantomData }));
    }

    fn register_once<T: 'static>(&mut self, f: impl AsyncFnOnce(&Registry) -> T + 'static) {
        let ctor: Box<dyn ErasedOnceCtor> = Box::new(OnceCtor { f, output: PhantomData });
        self.once_ctors.get_mut().insert(TypeId::of::<T>(), ctor);
    }

    async fn resolve_boxed<T: 'static>(&self) -> T {
        let ctor = &self.async_ctors[&TypeId::of::<T>()];
        *ctor.construct(self).await.downcast::<T>().expect("value type matches key")
    }

    async fn resolve_slot<T: 'static>(&self) -> T {
        let ctor = &self.async_ctors[&TypeId::of::<T>()];
        let mut slot: Option<T> = None;
        ctor.construct_into(self, &mut slot).await;
        slot.expect("constructor filled the slot")
    }

    fn resolve_sync<T: 'static>(&self) -> T {
        let mut slot: Option<T> = None;
        self.sync_ctors[&TypeId::of::<T>()].construct_into(self, &mut slot);
        slot.expect("constructor filled the slot")
    }

    async fn resolve_once<T: 'static>(&self) -> T {
        let ctor = self.once_ctors.borrow_mut().remove(&TypeId::of::<T>()).expect("registered once");
        *ctor.construct(self).await.downcast::<T>().expect("value type matches key")
    }
}

#[derive(Debug, PartialEq)]
struct Config {
    base: u64,
}

/// Depends on `Config`, resolved through the boxed-output path.
#[derive(Debug, PartialEq)]
struct ServiceBoxed {
    value: u64,
}

/// Depends on `Config`, resolved through the slot path.
#[derive(Debug, PartialEq)]
struct ServiceSlot {
    value: u64,
}

#[derive(Debug, PartialEq)]
struct SyncConfig {
    base: u64,
}

#[derive(Debug, PartialEq)]
struct Pool {
    connections: Vec<u8>,
}

fn main() {
    let mut registry = Registry::default();
    registry.register(async |_: &Registry| Config { base: 40 });
    // These constructors' futures borrow the registry argument to resolve a dependency.
    registry.register(async |r: &Registry| ServiceBoxed { value: r.resolve_boxed::<Config>().await.base + 2 });
    registry.register(async |r: &Registry| ServiceSlot { value: r.resolve_slot::<Config>().await.base + 2 });
    registry.register_sync(|_: &Registry| SyncConfig { base: 40 });
    // An `AsyncFnOnce`-only closure: it moves the captured `Vec` into the constructed value.
    let connections = vec![1, 2, 3];
    registry.register_once(async move |_: &Registry| Pool { connections });

    let ctor = async |_: &Registry| Config { base: 40 };
    let (value, static_call) = count_allocations(|| block_on(ctor(&registry)));
    assert_eq!(value, Config { base: 40 });
    let (value, boxed_leaf) = count_allocations(|| block_on(registry.resolve_boxed::<Config>()));
    assert_eq!(value, Config { base: 40 });
    let (value, slot_leaf) = count_allocations(|| block_on(registry.resolve_slot::<Config>()));
    assert_eq!(value, Config { base: 40 });
    let (value, boxed_nested) = count_allocations(|| block_on(registry.resolve_boxed::<ServiceBoxed>()));
    assert_eq!(value, ServiceBoxed { value: 42 });
    let (value, slot_nested) = count_allocations(|| block_on(registry.resolve_slot::<ServiceSlot>()));
    assert_eq!(value, ServiceSlot { value: 42 });
    let (value, sync_slot) = count_allocations(|| registry.resolve_sync::<SyncConfig>());
    assert_eq!(value, SyncConfig { base: 40 });
    let (value, once_boxed) = count_allocations(|| block_on(registry.resolve_once::<Pool>()));
    assert_eq!(value, Pool { connections: vec![1, 2, 3] });

    println!("RESULT allocations per resolve: static AsyncFn call = {static_call}");
    println!("RESULT allocations per resolve: erased AsyncFn, Box<dyn Any> output = {boxed_leaf}");
    println!("RESULT allocations per resolve: erased AsyncFn, caller slot = {slot_leaf}");
    println!("RESULT allocations per resolve: erased AsyncFn with one erased dependency, boxed = {boxed_nested}");
    println!("RESULT allocations per resolve: erased AsyncFn with one erased dependency, slot = {slot_nested}");
    println!("RESULT allocations per resolve: erased sync Fn, caller slot = {sync_slot}");
    println!("RESULT allocations per resolve: erased AsyncFnOnce, Box<dyn Any> output = {once_boxed}");
    assert_eq!(
        [static_call, boxed_leaf, slot_leaf, boxed_nested, slot_nested, sync_slot, once_boxed],
        [0, 2, 1, 4, 2, 0, 2]
    );
}
