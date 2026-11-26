//! `#[diagnostic::on_unimplemented]` (stable since 1.78) on `Provides<T, I>` replaces the E0277
//! headline with "missing dependency: `Mailer` is not registered" (the trait's generic `{T}` is
//! interpolated) and adds a label and note. Without `do_not_recommend` the "required for ..."
//! chain through the registered entries is still printed. Must not compile.
//@ type: bin
//@ stable: error[E0277] "missing dependency: `Mailer` is not registered"
//@ nightly: error[E0277] "missing dependency: `Mailer` is not registered"

use std::marker::PhantomData;

pub struct Nil;
pub struct Cons<H, T>(pub H, pub T);
pub struct Here;
pub struct There<I>(PhantomData<I>);

#[diagnostic::on_unimplemented(
    message = "missing dependency: `{T}` is not registered",
    label = "`{T}` is requested here, but no registry entry provides it",
    note = "add a provider for `{T}` to the registry before resolving it"
)]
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
