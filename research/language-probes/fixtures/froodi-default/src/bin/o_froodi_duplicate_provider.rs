//! o_froodi_control with a second `u32` provider: when a dependent requests the duplicated type,
//! `registry!` fails to compile. Stable 1.100 reports a plain E0283 "type annotations needed"
//! ("cannot infer type for type parameter `Path`", froodi's inferred provider index, with both
//! `ProviderPath` impls listed) without froodi's custom text. Nightly 1.102 reports the terser
//! E0282 "type annotations needed" without the impl list; with `-Znext-solver=coherence` it is
//! E0283 again (h_duplicate_dep_nested reproduces this without froodi).
//@ type: bin
//@ stable: error[E0283] "type annotations needed" "cannot infer type for type parameter `Path`" "ProviderPath<u32, _>` found in the `froodi` crate" !"no registration provides"
//@ nightly: error[E0282] "type annotations needed" !"no registration provides" !"multiple `impl`s"
//@ nightly[-Znext-solver=coherence]: error[E0283] "cannot infer type for type parameter `Path`"

use froodi::{Container, DefaultScope::App, Inject, InstantiateErrorKind, registry};

fn main() {
    let container = Container::new(registry! {
        provide(App, || Ok::<_, InstantiateErrorKind>(7u32)),
        provide(App, || Ok::<_, InstantiateErrorKind>(3u32)),
        provide(App, |Inject(limit): Inject<u32>| Ok::<_, InstantiateErrorKind>(*limit > 5)),
    });
    let over_limit = container.get::<bool>().unwrap();
    assert!(*over_limit);
    println!("RESULT Container::get::<bool>() built through Inject<u32> = {}", *over_limit);
}
