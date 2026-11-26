//! `#[derive(CoercePointee)]` lets a custom smart pointer (e.g. a DI handle `Ref<T>`) coerce
//! `Ref<Concrete>` to `Ref<dyn Trait>` as `Arc` does. Without it a library handle type cannot be
//! unsized implicitly and needs explicit conversion functions per trait.
//@ type: bin
//@ run
//@ stable: error[E0658] "use of unstable library feature `derive_coerce_pointee`"
//@ nightly: error[E0658] "use of unstable library feature `derive_coerce_pointee`"
//@ nightly+gate: ok "coerced to Ref<dyn Greeter>"

#![cfg_attr(nightly_probe, feature(derive_coerce_pointee))]

use std::marker::CoercePointee;
use std::sync::Arc;

#[derive(CoercePointee)]
#[repr(transparent)]
struct Ref<T: ?Sized>(Arc<T>);

trait Greeter {
    fn greet(&self) -> String;
}

struct English;

impl Greeter for English {
    fn greet(&self) -> String {
        String::from("hello")
    }
}

fn main() {
    let concrete: Ref<English> = Ref(Arc::new(English));
    let erased: Ref<dyn Greeter> = concrete;
    assert_eq!(erased.0.greet(), "hello");
    println!("RESULT Ref<English> coerced to Ref<dyn Greeter>: {}", erased.0.greet());
}
