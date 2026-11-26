//! The Polonius pattern in the shape a DI registry needs: a `TypeId`-keyed get-or-create whose
//! constructors resolve their own dependencies through the same `&mut Registry`, so the entry API
//! cannot express it (the entry would borrow the map while the constructor needs it). NLL
//! (stable 1.100, nightly with `-Zpolonius=off`) rejects the single-lookup form with three E0499
//! errors; Polonius Alpha (nightly default) accepts it, and a hit hashes the key once.
//! n_polonius_registry_double_lookup is the form that stable accepts.
//@ type: bin
//@ run
//@ stable: error[E0499] "cannot borrow `*self` as mutable more than once at a time" "cannot borrow `self.instances` as mutable more than once at a time" "aborting due to 3 previous errors"
//@ nightly: ok "RESULT hashes per hit: 1"
//@ nightly[-Zpolonius=off]: error[E0499] "cannot borrow `*self` as mutable more than once at a time" "aborting due to 3 previous errors"

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::hash::{BuildHasher, DefaultHasher};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Hash computations so far: one per map lookup or insert.
static HASHES: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
struct CountingState;

impl BuildHasher for CountingState {
    type Hasher = DefaultHasher;

    fn build_hasher(&self) -> DefaultHasher {
        HASHES.fetch_add(1, Ordering::Relaxed);
        DefaultHasher::new()
    }
}

#[derive(Default)]
pub struct Registry {
    instances: HashMap<TypeId, Box<dyn Any>, CountingState>,
    constructed: u32,
}

pub trait Construct: Any + Sized {
    fn construct(registry: &mut Registry) -> Self;
}

impl Registry {
    pub fn get_or_create<T: Construct>(&mut self) -> &mut T {
        if let Some(existing) = self.instances.get_mut(&TypeId::of::<T>()) {
            return existing.downcast_mut::<T>().unwrap();
        }
        let value = T::construct(self);
        self.constructed += 1;
        self.instances.insert(TypeId::of::<T>(), Box::new(value));
        self.instances.get_mut(&TypeId::of::<T>()).unwrap().downcast_mut::<T>().unwrap()
    }
}

struct Config {
    url: &'static str,
}

impl Construct for Config {
    fn construct(_: &mut Registry) -> Self {
        Config { url: "postgres://db" }
    }
}

struct Database {
    url: &'static str,
    queries: u32,
}

impl Construct for Database {
    fn construct(registry: &mut Registry) -> Self {
        Database { url: registry.get_or_create::<Config>().url, queries: 0 }
    }
}

fn main() {
    let mut registry = Registry::default();
    registry.get_or_create::<Database>().queries += 1;
    let before = HASHES.load(Ordering::Relaxed);
    registry.get_or_create::<Database>().queries += 1;
    let hit_hashes = HASHES.load(Ordering::Relaxed) - before;
    let database = registry.get_or_create::<Database>();
    assert_eq!((database.url, database.queries), ("postgres://db", 2));
    assert_eq!((registry.constructed, hit_hashes), (2, 1));
    println!("RESULT 3 requests for Database constructed Config and Database once each (constructed = 2)");
    println!("RESULT hashes per hit: {hit_hashes}");
}
