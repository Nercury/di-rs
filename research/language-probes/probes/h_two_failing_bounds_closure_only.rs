//! Control for h_two_failing_bounds: the same `register` call with a closure that still captures
//! the `Rc` but returns a `u32`, so only `F: Send` fails. Now rustc reports the closure's error
//! and names the captured variable; this is the error a user of h_two_failing_bounds sees after
//! fixing the first one.
//@ type: lib
//@ stable: error[E0277] "`Rc<u32>` cannot be sent between threads safely" "within `{closure@" "required because `shared` is used within this closure" "aborting due to 1 previous error"
//@ nightly: error[E0277] "`Rc<u32>` cannot be sent between threads safely" "within `{closure@" "required because `shared` is used within this closure" "aborting due to 1 previous error"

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
    let _value = register(move || *shared);
}
