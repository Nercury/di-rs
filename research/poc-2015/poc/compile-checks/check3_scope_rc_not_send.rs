// Check 3: in the thread-safe variant `Scope<T>` is `Send` only when `T` is. Rejected build:
// `Scope<Rc<i32>>`. Control (`--cfg control`): `Scope<Arc<i32>>`, which must compile.
#![allow(dead_code)]

#[path = "../src/send.rs"]
mod send;

#[cfg(not(control))]
type Shared = std::rc::Rc<i32>;
#[cfg(control)]
type Shared = std::sync::Arc<i32>;

fn assert_send<T: Send>() {}

pub fn probe() {
    assert_send::<send::Scope<Shared>>();
}
