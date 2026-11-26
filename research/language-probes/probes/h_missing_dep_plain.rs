//! Baseline for the missing-dependency diagnostics: the type-level registry from
//! h_typelevel_registry without diagnostic attributes. Resolving an unregistered `Mailer` fails
//! with E0277 at the end of the list (`Nil: Provides<Mailer, _>`) plus a "required for ..." chain
//! through every registered entry. Must not compile.
//@ type: bin
//@ stable: error[E0277] "the trait bound `Nil: Provides<Mailer, _>` is not satisfied"
//@ nightly: error[E0277] "the trait bound `Nil: Provides<Mailer, _>` is not satisfied"

use std::marker::PhantomData;

pub struct Nil;
pub struct Cons<H, T>(pub H, pub T);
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

struct Config;
struct Database;
struct Mailer;

fn main() {
    let registry = Cons(Config, Cons(Database, Nil));
    let _config: &Config = resolve(&registry);
    let _mailer: &Mailer = resolve(&registry);
}
