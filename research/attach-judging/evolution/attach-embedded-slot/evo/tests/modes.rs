//! Thread probes on attach-embedded-slot with a mode parameter on the registry (di-mode).
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use di_mode::{Admits, AsAny, Host, Local, Mode, Registry, Seat, Shared, Slot};

fn assert_send<T: Send>() {}
fn assert_sync<T: Sync>() {}

// ---- T1: a shared registry; what it builds crosses threads because the CONTRACT says Send.

pub trait Job: Any + Send {
    fn run(&mut self) -> u64;
}
di_mode::contract!(Job);

pub struct Worker {
    mods: Slot<dyn Job>,
    pub name: String,
}
impl Host for Worker {
    type Mod = dyn Job;
    fn slot(&mut self) -> &mut Slot<dyn Job> {
        &mut self.mods
    }
}
impl Worker {
    pub fn run(&mut self) -> u64 {
        self.mods.iter_mut().map(|job| job.run()).sum()
    }
}

struct Counter(u64);
impl Job for Counter {
    fn run(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
}

/// One registration function for every registry mode.
fn register_counter<T: Mode>(registry: &mut Registry<T>) {
    registry.attach_send(|_, _: &mut Worker| Counter(10));
    registry.patch_send(|_, worker: &mut Worker| worker.name.push('!'));
}

#[test]
fn t1_shared_registry_and_a_send_contract() {
    assert_send::<Registry<Shared>>();
    assert_sync::<Registry<Shared>>();
    assert_send::<Worker>();

    let mut registry = Registry::<Shared>::new();
    register_counter(&mut registry);
    let totals: Vec<(String, u64)> = std::thread::scope(|threads| {
        let workers: Vec<_> = (0..4)
            .map(|n| {
                let registry = &registry;
                threads.spawn(move || {
                    let mut worker = registry.build(|mods| Worker { mods, name: format!("w{n}") });
                    worker.run();
                    std::thread::spawn(move || (worker.name.clone(), worker.run())).join().unwrap()
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().unwrap()).collect()
    });
    assert_eq!(totals, [("w0!".to_string(), 12), ("w1!".to_string(), 12), ("w2!".to_string(), 12), ("w3!".to_string(), 12)]);

    // The same registration in a single-threaded registry, next to a function that captures an Rc.
    let mut registry = Registry::<Local>::new();
    register_counter(&mut registry);
    let seen = Rc::new(Cell::new(0));
    let s = seen.clone();
    registry.patch(move |_, _: &mut Worker| s.set(s.get() + 1));
    let mut worker = registry.build(|mods| Worker { mods, name: "local".to_string() });
    assert_eq!((worker.run(), seen.get()), (11, 1));
}

// ---- T2: who decides whether a parent can cross threads? The parent's crate, through its
// contract. A base crate that wants to leave the choice to the app has to make its parent type
// generic over the contract object, and that parameter then appears in every mod's registration.

pub trait WindowMod: Any {
    fn on_resize(&mut self, _size: &mut (u32, u32)) {}
}

// What `contract!` writes, for both flavours of the contract object.
impl<C: WindowMod> Admits<C> for dyn WindowMod {
    fn erase(seat: Box<Seat<Self, C>>) -> Box<Seat<Self>> {
        seat
    }
}
impl<C: WindowMod + Send> Admits<C> for dyn WindowMod + Send {
    fn erase(seat: Box<Seat<Self, C>>) -> Box<Seat<Self>> {
        seat
    }
}
impl AsAny for dyn WindowMod {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
impl AsAny for dyn WindowMod + Send {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

pub struct Window<M: ?Sized = dyn WindowMod> {
    mods: Slot<M>,
    pub size: (u32, u32),
}

impl<M: ?Sized + 'static> Host for Window<M> {
    type Mod = M;
    fn slot(&mut self) -> &mut Slot<M> {
        &mut self.mods
    }
}

impl<M: ?Sized + WindowMod> Window<M> {
    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        for m in self.mods.iter_mut() {
            m.on_resize(&mut self.size);
        }
    }
}

struct Logger {
    resizes: u32,
}
impl WindowMod for Logger {
    fn on_resize(&mut self, _size: &mut (u32, u32)) {
        self.resizes += 1;
    }
}

/// A mod crate that serves both flavours of Window and both registry modes: two type parameters.
fn register_logger<M, T>(registry: &mut Registry<T>)
where
    M: ?Sized + Admits<Logger> + 'static,
    T: Mode,
{
    registry.attach_send(|_, _: &mut Window<M>| Logger { resizes: 0 });
}

#[test]
fn t2_a_parent_generic_over_its_contract() {
    assert_send::<Window<dyn WindowMod + Send>>();

    let mut registry = Registry::<Shared>::new();
    register_logger::<dyn WindowMod + Send, _>(&mut registry);
    let mut window: Window<dyn WindowMod + Send> = registry.build(|mods| Window { mods, size: (0, 0) });
    window.resize(1, 1);
    let resizes = std::thread::spawn(move || {
        window.resize(2, 2);
        window.mods.get::<Logger>().map(|logger| logger.resizes)
    })
    .join()
    .unwrap();
    assert_eq!(resizes, Some(2));

    let mut registry = Registry::<Local>::new();
    register_logger::<dyn WindowMod, _>(&mut registry);
    let mut window: Window = registry.build(|mods| Window { mods, size: (0, 0) });
    window.resize(1, 1);
    assert_eq!(window.mods.get::<Logger>().map(|logger| logger.resizes), Some(1));
}
