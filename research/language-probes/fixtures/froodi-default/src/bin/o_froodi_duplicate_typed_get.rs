//! o_froodi_duplicate_unrequested with `TypedContainer` (froodi's container that also checks
//! `get::<T>()` at compile time) instead of `Container`: each `get::<u32>()` becomes a request
//! and fails to compile. Stable 1.100 reports both calls, E0283 each, listing the two matching
//! `ProviderPath` impls. Nightly 1.102 reports only the first, as E0282 at the method call,
//! without the impl list. Both are ambiguity errors, reported after the whole function is
//! checked (o_froodi_duplicate_typed_get_masked), and every reported error taints the function:
//! rustc then still reports an E0283 that lists matching impls, but cancels the E0282 kinds ("the
//! rest get canceled as duplicates once the `infcx` is tainted", `report_fulfillment_errors` and
//! `maybe_report_ambiguity` in rustc_trait_selection, both versions), so the second call is
//! silent on nightly. The old solver on the same nightly reports both again.
//@ type: bin
//@ stable: error[E0283] "type annotations needed" "ProviderPath<u32, _>` found in the `froodi` crate" "due to 2 previous errors"
//@ nightly: error[E0282] "type annotations needed" "due to 1 previous error" !"multiple `impl`s"
//@ nightly[-Znext-solver=coherence]: error[E0283] "type annotations needed" "due to 2 previous errors"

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
    assert_eq!((first, second), (3, 7));
    println!("RESULT duplicate u32 providers compile when unrequested; get::<u32>() returns the last one: [7, 3] -> {first}, [3, 7] -> {second}");
}
