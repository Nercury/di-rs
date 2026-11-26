//! Two failing bounds in one call yield one error. `register` requires
//! `F: FnOnce() -> T + Send` and `T: Send`; a closure that captures an `Rc` and returns an `Rc`
//! violates both, yet rustc reports a single E0277, for `T: Send` (the returned `Rc`). The
//! closure's own failure (h_two_failing_bounds_closure_only) appears only on the next compile,
//! after `T` is fixed; h_closure_send_masked_by_other_error shows why. The result is the same with
//! the next-generation trait solver (nightly's default, and explicit `-Znext-solver=globally`)
//! and with the old one (`-Znext-solver=coherence`). h_two_failing_bounds_control (`Arc` instead
//! of `Rc`) compiles.
//@ type: lib
//@ stable: error[E0277] "`Rc<u32>` cannot be sent between threads safely" "= help: the trait `Send` is not implemented for `Rc<u32>`" "T: Send + 'static," "aborting due to 1 previous error" !"used within this closure" !"within `{closure@"
//@ nightly: error[E0277] "= help: the trait `Send` is not implemented for `Rc<u32>`" "aborting due to 1 previous error" !"used within this closure" !"within `{closure@"
//@ nightly[-Znext-solver=globally]: error[E0277] "= help: the trait `Send` is not implemented for `Rc<u32>`" "aborting due to 1 previous error" !"used within this closure" !"within `{closure@"
//@ nightly[-Znext-solver=coherence]: error[E0277] "= help: the trait `Send` is not implemented for `Rc<u32>`" "aborting due to 1 previous error" !"used within this closure" !"within `{closure@"

use std::rc::Rc;

pub fn register<F, T>(ctor: F) -> T
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    ctor()
}

pub fn wire() {
    let shared: Rc<u32> = Rc::new(5);
    let _value = register(move || Rc::clone(&shared));
}
