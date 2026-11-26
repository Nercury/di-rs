//! o_froodi_duplicate_typed_get plus one unrelated type error placed after the two
//! `get::<u32>()` calls. Both toolchains then report only the E0308: the duplicate-provider
//! errors (E0283 on stable 1.100, E0282 on nightly 1.102) are ambiguity errors, which rustc
//! reports at the end of a function's type check and skips when the function already has an
//! error (`if fcx.infcx.tainted_by_errors().is_none() { fcx.report_ambiguity_errors(); }` in
//! rustc_hir_typeck/src/lib.rs of both versions). An error emitted while the calls are checked
//! would come before the later E0308 and survive it.
//@ type: bin
//@ stable: error[E0308] "due to 1 previous error" !"type annotations needed"
//@ nightly: error[E0308] "due to 1 previous error" !"type annotations needed"
//@ nightly[-Znext-solver=coherence]: error[E0308] "due to 1 previous error" !"type annotations needed"

use froodi::{DefaultScope::App, InstantiateErrorKind, TypedContainer, TypedContainerExt as _, registry};

fn main() {
    let seven_then_three = TypedContainer::new(registry! {
        provide(App, || Ok::<_, InstantiateErrorKind>(7u32)),
        provide(App, || Ok::<_, InstantiateErrorKind>(3u32)),
    });
    let three_then_seven = TypedContainer::new(registry! {
        provide(App, || Ok::<_, InstantiateErrorKind>(3u32)),
        provide(App, || Ok::<_, InstantiateErrorKind>(7u32)),
    });
    let first = *seven_then_three.get::<u32>().unwrap();
    let second = *three_then_seven.get::<u32>().unwrap();
    let unrelated: u32 = "not a number";
    assert_eq!((first, second), (3, 7));
    println!("RESULT duplicate u32 providers compile when unrequested; get::<u32>() returns the last one: [7, 3] -> {first}, [3, 7] -> {second}");
}
