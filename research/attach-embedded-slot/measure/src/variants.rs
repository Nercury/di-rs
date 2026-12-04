//! The inner mechanisms di could have used, measured side by side: how a slot stores its mods,
//! how the registry finds the mods of a parent type, and how a parent's method reaches its mods.
//! di uses `Chain` and the identity hasher, and offers both ways of dispatch.
//!
//! The slot variants are local copies reduced to seating, dispatching and dropping, so that one
//! harness can run all three; they are not used by the scenario.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::hint::black_box;
use std::mem::size_of;
use std::rc::Rc;

use di::{Host, Registry, Slot};

use crate::counting;
use crate::timing::{Bench, Workload};

/// The contract of the test slots.
trait Hook {
    fn poke(&mut self, sum: &mut u64);
}

/// A mod with eight bytes of state.
struct Counter(u64);

impl Hook for Counter {
    fn poke(&mut self, sum: &mut u64) {
        self.0 += 1;
        *sum += self.0;
    }
}

/// A way to store the mods of one parent. Every variant drops them last seated first.
trait Storage: Default {
    const NAME: &'static str;
    fn seat(&mut self, value: Counter);
    fn poke_all(&mut self, sum: &mut u64);
}

/// What `di::Slot` is: each value in one allocation together with the link to the next.
#[derive(Default)]
struct Chain {
    first: Option<Box<Node<dyn Hook>>>,
}

struct Node<C: ?Sized> {
    // Before `value`, so that the mods seated later are dropped first.
    next: Option<Box<Node<dyn Hook>>>,
    value: C,
}

impl Storage for Chain {
    const NAME: &'static str = "chain";

    fn seat(&mut self, value: Counter) {
        let mut link = &mut self.first;
        while let Some(node) = link {
            link = &mut node.next;
        }
        *link = Some(Box::new(Node { next: None, value }));
    }

    fn poke_all(&mut self, sum: &mut u64) {
        let mut link = self.first.as_deref_mut();
        while let Some(node) = link {
            node.value.poke(sum);
            link = node.next.as_deref_mut();
        }
    }
}

/// The 2015 shape: a vector of boxed values.
#[derive(Default)]
struct Boxes(Vec<Box<dyn Hook>>);

impl Storage for Boxes {
    const NAME: &'static str = "vec-of-box";

    fn seat(&mut self, value: Counter) {
        self.0.push(Box::new(value));
    }

    fn poke_all(&mut self, sum: &mut u64) {
        for hook in &mut self.0 {
            hook.poke(sum);
        }
    }
}

impl Drop for Boxes {
    fn drop(&mut self) {
        while let Some(last) = self.0.pop() {
            drop(last);
        }
    }
}

/// A vector of boxed values that skips the vector while there is one value.
#[derive(Default)]
enum OneOrMany {
    #[default]
    Empty,
    One(Box<dyn Hook>),
    Many(Boxes),
}

impl Storage for OneOrMany {
    const NAME: &'static str = "one-or-vec";

    fn seat(&mut self, value: Counter) {
        *self = match std::mem::take(self) {
            OneOrMany::Empty => OneOrMany::One(Box::new(value)),
            OneOrMany::One(first) => OneOrMany::Many(Boxes(vec![first, Box::new(value)])),
            OneOrMany::Many(mut all) => {
                all.0.push(Box::new(value));
                OneOrMany::Many(all)
            }
        };
    }

    fn poke_all(&mut self, sum: &mut u64) {
        match self {
            OneOrMany::Empty => {}
            OneOrMany::One(hook) => hook.poke(sum),
            OneOrMany::Many(all) => all.poke_all(sum),
        }
    }
}

fn fill<S: Storage>(mods: usize) -> S {
    let mut slot = S::default();
    for seed in 0..mods {
        slot.seat(Counter(black_box(seed as u64)));
    }
    slot
}

/// The names of the two workloads of one slot row.
fn slot_names<S: Storage>(mods: usize) -> (String, String) {
    (format!("{} x{mods} create+drop", S::NAME), format!("{} x{mods} dispatch", S::NAME))
}

fn slot_workloads<S: Storage + 'static>(mods: usize) -> [Workload; 2] {
    let (create_drop, dispatch) = slot_names::<S>(mods);
    [
        Workload::new(create_drop, move |timer| {
            timer.time(|iterations| {
                for _ in 0..iterations {
                    let mut slot = fill::<S>(black_box(mods));
                    black_box(&mut slot);
                }
            })
        }),
        Workload::new(dispatch, move |timer| {
            let mut slot = fill::<S>(mods);
            timer.time(|iterations| {
                let mut sum = 0;
                for _ in 0..iterations {
                    black_box(&mut slot).poke_all(&mut sum);
                }
                black_box(sum);
            })
        }),
    ]
}

fn print_slot_row<S: Storage>(bench: &Bench, mods: usize) {
    let ((), counts) = counting::count(|| drop(black_box(fill::<S>(mods))));
    let (create_drop, dispatch) = slot_names::<S>(mods);
    println!(
        "VARIANT slot {:<10} mods={mods} allocs={} bytes={} slot_bytes={} create_drop_ns={:.1} dispatch_ns={:.2}",
        S::NAME,
        counts.events(),
        counts.bytes,
        size_of::<S>(),
        bench.ns(&create_drop),
        bench.ns(&dispatch),
    );
}

/// Passes a `TypeId` through as its own hash, like `di::Registry` does.
#[derive(Default)]
struct IdentityHasher(u64);

impl Hasher for IdentityHasher {
    fn write_u64(&mut self, id: u64) {
        self.0 = id;
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

struct Marker<const N: usize>;

macro_rules! marker_ids {
    ($($n:literal)*) => { [$(TypeId::of::<Marker<$n>>()),*] };
}

const LOOKUPS: [&str; 3] = ["hashmap-siphash", "hashmap-identity", "vec-linear"];

fn lookup_workloads(
    name: &str,
    types: usize,
    find: impl Fn(&TypeId) -> Option<usize> + Clone + 'static,
) -> [Workload; 2] {
    let ids = marker_ids!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31);
    // The type registered last: the worst case for the linear scan.
    let hit = ids[types - 1];
    let miss = TypeId::of::<Marker<999>>();
    [("hit", hit), ("miss", miss)].map(|(kind, key)| {
        let find = find.clone();
        Workload::new(format!("{name} {types} {kind}"), move |timer| {
            timer.time(|iterations| {
                for _ in 0..iterations {
                    black_box(find(black_box(&key)));
                }
            })
        })
    })
}

fn lookups(types: usize) -> [[Workload; 2]; 3] {
    let ids = marker_ids!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31);
    let ids = &ids[..types];
    let sip: Rc<HashMap<TypeId, usize>> = Rc::new(ids.iter().copied().zip(0..).collect());
    let identity: Rc<HashMap<TypeId, usize, BuildHasherDefault<IdentityHasher>>> =
        Rc::new(ids.iter().copied().zip(0..).collect());
    let linear: Rc<Vec<(TypeId, usize)>> = Rc::new(ids.iter().copied().zip(0..).collect());
    [
        lookup_workloads(LOOKUPS[0], types, move |key| sip.get(key).copied()),
        lookup_workloads(LOOKUPS[1], types, move |key| identity.get(key).copied()),
        lookup_workloads(LOOKUPS[2], types, move |key| {
            linear.iter().find(|(id, _)| id == key).map(|&(_, index)| index)
        }),
    ]
}

/// A contract with one method for each way a parent can call its mods.
trait Tick: Any {
    /// Called with the fields beside the slot (a split borrow).
    fn beside(&mut self, total: &mut u64);
    /// Called with the whole parent (`Slot::lend`).
    fn lent(&mut self, ticker: &mut Ticker);
}

di::contract!(Tick);

struct Ticker {
    mods: Slot<dyn Tick>,
    total: u64,
}

impl Host for Ticker {
    type Mod = dyn Tick;

    fn slot(&mut self) -> &mut Slot<dyn Tick> {
        &mut self.mods
    }
}

impl Ticker {
    /// A ticker with two mods, built through a registry.
    fn with_two_mods() -> Ticker {
        let mut registry = Registry::new();
        registry.attach(|_, _: &mut Ticker| Step(1));
        registry.attach(|_, _: &mut Ticker| Step(2));
        registry.build(|mods| Ticker { mods, total: 0 })
    }

    fn tick_beside(&mut self) {
        for m in self.mods.iter_mut() {
            m.beside(&mut self.total);
        }
    }

    fn tick_lent(&mut self) {
        Slot::lend(self, |m, ticker| m.lent(ticker));
    }
}

struct Step(u64);

impl Tick for Step {
    fn beside(&mut self, total: &mut u64) {
        self.0 += 1;
        *total += self.0;
    }

    fn lent(&mut self, ticker: &mut Ticker) {
        self.0 += 1;
        ticker.total += self.0;
    }
}

/// A way to call the mods, by name.
type Dispatch = (&'static str, fn(&mut Ticker));

const DISPATCHES: [Dispatch; 2] = [("split-borrow", Ticker::tick_beside), ("lend", Ticker::tick_lent)];

fn dispatch_workloads() -> [Workload; 2] {
    DISPATCHES.map(|(name, tick)| {
        Workload::new(format!("dispatch {name}"), move |timer| {
            let mut ticker = Ticker::with_two_mods();
            timer.time(|iterations| {
                for _ in 0..iterations {
                    tick(black_box(&mut ticker));
                }
                black_box(ticker.total);
            })
        })
    })
}

const MODS: [usize; 3] = [1, 2, 4];
const TYPES: [usize; 2] = [2, 32];

/// Every variant workload, by name.
pub fn workloads() -> Vec<Workload> {
    let mut all = Vec::new();
    for mods in MODS {
        all.extend(slot_workloads::<Chain>(mods));
        all.extend(slot_workloads::<Boxes>(mods));
        all.extend(slot_workloads::<OneOrMany>(mods));
    }
    for types in TYPES {
        all.extend(lookups(types).into_iter().flatten());
    }
    all.extend(dispatch_workloads());
    all
}

/// Prints one line per variant from a bench that has run [`workloads`].
pub fn report(bench: &Bench) {
    for mods in MODS {
        print_slot_row::<Chain>(bench, mods);
        print_slot_row::<Boxes>(bench, mods);
        print_slot_row::<OneOrMany>(bench, mods);
    }
    for types in TYPES {
        for name in LOOKUPS {
            println!(
                "VARIANT lookup {name:<16} types={types} hit_ns={:.2} miss_ns={:.2}",
                bench.ns(&format!("{name} {types} hit")),
                bench.ns(&format!("{name} {types} miss")),
            );
        }
    }
    for (name, _) in DISPATCHES {
        println!("VARIANT dispatch {name:<12} mods=2 ns={:.2}", bench.ns(&format!("dispatch {name}")));
    }
}
