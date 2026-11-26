// Shows that `assert_not_impl!` (used for the negative static assertions in `src/assertions.rs`) is
// not vacuous: it rejects a type that does implement the trait. Rejected build:
// `assert_not_impl!(send::Scope<Arc<i32>>: Send)`, false because `Arc<i32>: Send`. Control
// (`--cfg control`): the same assertion for `send::Scope<Rc<i32>>`, which is true and must compile.
#![allow(dead_code)]

#[macro_use]
#[path = "../src/static_assert.rs"]
mod static_assert;
#[path = "../src/send.rs"]
mod send;

#[cfg(not(control))]
type Shared = std::sync::Arc<i32>;
#[cfg(control)]
type Shared = std::rc::Rc<i32>;

assert_not_impl!(send::Scope<Shared>: Send);
