//! o_froodi_control without the `u32` provider: a missing provider is a compile error. Stable
//! 1.100 reports E0277 with froodi's `#[diagnostic::on_unimplemented]` text ("no registration
//! provides `u32`") at the `registry!` call, followed by froodi's internal linking chain.
//! Nightly 1.102 reports only the root bound ("the trait bound `Registry<..>: IntoRegistry<_>`
//! is not satisfied") without froodi's text; the old trait solver on the same nightly
//! (`-Znext-solver=coherence`) prints the stable text again. The trigger is the projection
//! bounds in froodi's linking impls, at two layers (reproduced by h_missing_dep_projection_bound
//! and h_missing_dep_projection_bound_inner).
//@ type: bin
//@ stable: error[E0277] "no registration provides `u32`" "`u32` is requested here, but no `provide(...)` in the registry produces it" "due to 1 previous error"
//@ nightly: error[E0277] "IntoRegistry<_>` is not satisfied" "due to 1 previous error" !"no registration provides"
//@ nightly[-Znext-solver=coherence]: error[E0277] "no registration provides `u32`" "due to 1 previous error"

use froodi::{Container, DefaultScope::App, Inject, InstantiateErrorKind, registry};

fn main() {
    let container = Container::new(registry! {
        provide(App, |Inject(limit): Inject<u32>| Ok::<_, InstantiateErrorKind>(*limit > 5)),
    });
    let over_limit = container.get::<bool>().unwrap();
    assert!(*over_limit);
    println!("RESULT Container::get::<bool>() built through Inject<u32> = {}", *over_limit);
}
