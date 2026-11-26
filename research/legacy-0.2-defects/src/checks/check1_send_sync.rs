//! Check 1: `di/src/scope.rs:47-48` declares `unsafe impl<T> Send/Sync for Scope<T>` for every
//! `T`, and `di/src/deps.rs:242-243` declares `unsafe impl Send/Sync for Deps`.
//!
//! The runtime cases move an `Rc` to another thread through a `Scope` and drop it there. Accesses
//! are sequenced by `join()`, so no data race (and no UB) happens; the point is that the compiler
//! accepted a program that safe Rust must reject, so a racing version is one step away.

use std::cell::RefCell;
use std::rc::Rc;
use std::thread;

use di::{Deps, Scope};

pub fn assert_send<T: Send>() {}
pub fn assert_sync<T: Sync>() {}

/// Compiles only because of the blanket impls. The same helpers reject `Rc<i32>` and
/// `RefCell<i32>` (controls in `must_not_compile`), so these assertions are meaningful.
pub fn static_assertions() {
    assert_send::<Scope<Rc<i32>>>();
    assert_sync::<Scope<Rc<i32>>>();
    assert_send::<Scope<RefCell<i32>>>();
    assert_sync::<Scope<RefCell<i32>>>();
    assert_send::<Deps>();
    assert_sync::<Deps>();
}

/// A `Send + Sync` parent type: `Scope<Plain>` would be `Send` even under a corrected
/// `unsafe impl<T: Send> Send for Scope<T>`, yet its children are type-erased `Box<dyn Any>`.
pub struct Plain;

thread_local! {
    /// Lets a `Send + Sync` `when_ready` closure keep a clone of a child `Rc` on this thread.
    static STASH: RefCell<Option<Rc<String>>> = const { RefCell::new(None) };
}

pub fn run() {
    static_assertions();
    println!(
        "RESULT check1.static: assert_send and assert_sync compiled for Scope<Rc<i32>>, \
         Scope<RefCell<i32>> and Deps (the same helpers reject Rc<i32>/RefCell<i32>: doctests)"
    );

    // An Rc crosses a thread boundary as the Scope's own object.
    let rc = Rc::new(7);
    let deps = Deps::new();
    let scope = deps.create(rc.clone()).expect("create Scope<Rc<i32>>");
    let before = Rc::strong_count(&rc);
    let main_id = thread::current().id();
    let dropped_on = thread::spawn(move || {
        drop(scope);
        thread::current().id()
    })
    .join()
    .expect("join");
    let after = Rc::strong_count(&rc);
    println!(
        "RESULT check1.rc-object: Scope<Rc<i32>> was accepted by thread::spawn; the Rc clone in it \
         was dropped on {dropped_on:?} while main ({main_id:?}) holds another clone; \
         strong_count seen on main went {before} -> {after} (non-atomic decrement from another thread)"
    );

    // An Rc crosses a thread boundary as a child of a Send + Sync parent.
    let mut deps = Deps::new();
    deps.attach(|_: &Deps, _: &mut Plain| Ok(Rc::new(String::from("child"))));
    deps.when_ready(|_: &Deps, child: &mut Rc<String>| {
        STASH.with(|s| *s.borrow_mut() = Some(child.clone()));
        Ok(())
    });
    let scope = deps.create(Plain).expect("create Scope<Plain>");
    let stashed = STASH
        .with(|s| s.borrow_mut().take())
        .expect("when_ready stored the child");
    let before = Rc::strong_count(&stashed);
    let dropped_on = thread::spawn(move || {
        drop(scope);
        thread::current().id()
    })
    .join()
    .expect("join");
    let after = Rc::strong_count(&stashed);
    println!(
        "RESULT check1.rc-child: Scope<Plain> (Plain: Send + Sync) owned an attached Rc<String> child; \
         it was dropped on {dropped_on:?} while main kept a clone; strong_count on main went \
         {before} -> {after}. Children are Box<dyn Any> without Send, so a T: Send bound on \
         Scope's impl would not fix this"
    );
}
