//! The duplicate `u32` provider of o_froodi_duplicate_provider without a dependent that
//! requests it compiles: `registry!` checks only the links that a factory requests, and
//! `Container::get::<T>()` is not checked at compile time. At runtime the provider registered
//! last wins (7 then 3 resolves to 3; 3 then 7 to 7), so a later registration silently overrides
//! an earlier one. o_froodi_duplicate_typed_get makes the same `get` a compile-time request.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use froodi::{Container, DefaultScope::App, InstantiateErrorKind, registry};

fn main() {
    let seven_then_three = Container::new(registry! {
        provide(App, || Ok::<_, InstantiateErrorKind>(7u32)),
        provide(App, || Ok::<_, InstantiateErrorKind>(3u32)),
    });
    let three_then_seven = Container::new(registry! {
        provide(App, || Ok::<_, InstantiateErrorKind>(3u32)),
        provide(App, || Ok::<_, InstantiateErrorKind>(7u32)),
    });
    let first = *seven_then_three.get::<u32>().unwrap();
    let second = *three_then_seven.get::<u32>().unwrap();
    assert_eq!((first, second), (3, 7));
    println!("RESULT duplicate u32 providers compile when unrequested; get::<u32>() returns the last one: [7, 3] -> {first}, [3, 7] -> {second}");
}
