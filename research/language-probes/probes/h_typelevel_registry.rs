//! A compile-time registry as a type-level list (`Cons<Config, Cons<Database, Nil>>`) with a
//! `Provides<T, Index>` trait resolves dependencies on stable without runtime bookkeeping: the
//! registry has the size of the equivalent hand-written struct, and resolution is a statically
//! dispatched chain of field accesses (no lookup, no `TypeId`, no allocation). The
//! h_missing_dep_* probes show the errors a missing dependency produces.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::marker::PhantomData;
use std::mem::size_of;

pub struct Nil;
pub struct Cons<H, T>(pub H, pub T);

/// Position markers: the index type is inferred, so callers never name it.
pub struct Here;
pub struct There<I>(PhantomData<I>);

pub trait Provides<T, I> {
    fn get(&self) -> &T;
}

impl<T, Rest> Provides<T, Here> for Cons<T, Rest> {
    fn get(&self) -> &T {
        &self.0
    }
}

impl<T, H, Rest: Provides<T, I>, I> Provides<T, There<I>> for Cons<H, Rest> {
    fn get(&self) -> &T {
        self.1.get()
    }
}

pub fn resolve<T, I, R: Provides<T, I>>(registry: &R) -> &T {
    registry.get()
}

struct Config {
    url: &'static str,
}

struct Database {
    pool_size: u32,
}

/// The struct one would write by hand to hold the same values.
struct HandWritten {
    config: Config,
    database: Database,
}

fn main() {
    let registry = Cons(Config { url: "postgres://db" }, Cons(Database { pool_size: 8 }, Nil));
    let config: &Config = resolve(&registry);
    let database: &Database = resolve(&registry);
    let size = size_of::<Cons<Config, Cons<Database, Nil>>>();
    assert_eq!(size, size_of::<HandWritten>());
    println!("RESULT resolved Config.url = {}, Database.pool_size = {}", config.url, database.pool_size);
    println!("RESULT size_of registry = {size}, size_of hand-written struct = {}", size_of::<HandWritten>());
}
