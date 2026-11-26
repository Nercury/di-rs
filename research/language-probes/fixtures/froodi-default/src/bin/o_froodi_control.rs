//! Control for the froodi registry probes (froodi 1.0.0-beta.20, default features): one `u32`
//! provider and a `bool` factory that depends on it through `Inject<u32>`. `registry!` links
//! each dependency to a provider at compile time, and the container resolves the dependent at
//! runtime. o_froodi_missing_provider removes the provider and o_froodi_duplicate_provider adds
//! a second one.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use froodi::{Container, DefaultScope::App, Inject, InstantiateErrorKind, registry};

fn main() {
    let container = Container::new(registry! {
        provide(App, || Ok::<_, InstantiateErrorKind>(7u32)),
        provide(App, |Inject(limit): Inject<u32>| Ok::<_, InstantiateErrorKind>(*limit > 5)),
    });
    let over_limit = container.get::<bool>().unwrap();
    assert!(*over_limit);
    println!("RESULT Container::get::<bool>() built through Inject<u32> = {}", *over_limit);
}
