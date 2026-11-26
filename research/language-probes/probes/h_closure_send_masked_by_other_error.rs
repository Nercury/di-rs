//! Why h_two_failing_bounds reports one error: whether a closure is `Send` depends on its capture
//! types, which are inferred by closure capture analysis at the end of the function's type check,
//! after type-inference fallback. When the function already has an error (there, the `T: Send`
//! one), fallback sets every still-unresolved type variable to the error type ("in order to
//! prevent unnecessary diagnostics", rustc_hir_typeck/src/fallback.rs in both 1.100.0 and the
//! 1.102 nightly), and the closure's capture tuple is one of them, so its `Send` failure is never
//! reported. Here an unrelated E0308 in `masked` hides the closure error that `unmasked` reports,
//! even though the E0308 comes later in the source, while a `Send` failure on a fully known type
//! is still reported after an E0308 (`holder_after_error`): four errors, not five. The captures
//! are typed `Rc<u32>`, so no integer variable is left for fallback to turn into the error type.
//@ type: lib
//@ stable: error[E0277] error[E0308] "within `Holder`, the trait `Send` is not implemented for `Rc<u32>`" "required because `shared` is used within this closure" "aborting due to 4 previous errors"
//@ nightly: error[E0277] error[E0308] "within `Holder`, the trait `Send` is not implemented for `Rc<u32>`" "required because `shared` is used within this closure" "aborting due to 4 previous errors"

use std::rc::Rc;

pub struct Holder(Rc<u32>);

pub fn register<F: FnOnce() + Send + 'static>(ctor: F) {}

pub fn store<T: Send + 'static>(value: T) {}

pub fn masked() {
    let shared: Rc<u32> = Rc::new(5);
    register(move || drop(shared));
    let wrong: u32 = "not a number";
}

pub fn holder_after_error() {
    let wrong: u32 = "not a number";
    store(Holder(Rc::new(6)));
}

pub fn unmasked() {
    let shared: Rc<u32> = Rc::new(5);
    register(move || drop(shared));
}
