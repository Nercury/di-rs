//! Programs that should not compile. Where the compiler rejects them they are `compile_fail`
//! doctests with the expected error code, paired with passing doctests where the contrast
//! matters; where it wrongly accepts them (because of `di`'s unsafe impls) they are `no_run`
//! doctests. Run with `cargo +stable test --doc -- --nocapture --test-threads=1`.
//!
//! # Controls for check 1
//!
//! The helper used by check 1 rejects `Rc<i32>` ...
//!
//! ```compile_fail,E0277
//! fn assert_send<T: Send>() {}
//! assert_send::<std::rc::Rc<i32>>();
//! ```
//!
//! ... and `RefCell<i32>` for `Sync` ...
//!
//! ```compile_fail,E0277
//! fn assert_sync<T: Sync>() {}
//! assert_sync::<std::cell::RefCell<i32>>();
//! ```
//!
//! ... while it accepts `di::Scope` wrapping them (this block compiles):
//!
//! ```
//! fn assert_send<T: Send>() {}
//! fn assert_sync<T: Sync>() {}
//! assert_send::<di::Scope<std::rc::Rc<i32>>>();
//! assert_sync::<di::Scope<std::rc::Rc<i32>>>();
//! assert_sync::<di::Scope<std::cell::RefCell<i32>>>();
//! ```
//!
//! # Data races the compiler accepts because of `Scope`'s impls
//!
//! Both programs are `no_run`: they are compiled but never executed, because running them is
//! undefined behavior (Miri is not installed on this machine, so they are not run under Miri
//! either). That they compile is the defect.
//!
//! `Send`: the scope's `Rc` and a clone on the main thread update one non-atomic refcount from
//! two threads at once.
//!
//! ```no_run
//! use std::rc::Rc;
//! let rc = Rc::new(0);
//! let deps = di::Deps::new();
//! let mut scope = deps.create(rc.clone()).unwrap();
//! let other = std::thread::spawn(move || {
//!     for _ in 0..1_000 {
//!         drop(scope.lock().unwrap().clone());
//!     }
//! });
//! for _ in 0..1_000 {
//!     drop(rc.clone());
//! }
//! other.join().unwrap();
//! ```
//!
//! `Sync`: the derived `Debug` of `Scope<RefCell<i32>>` calls `RefCell::try_borrow`, which writes
//! the non-atomic borrow flag, from two threads sharing `&Scope`.
//!
//! ```no_run
//! let deps = di::Deps::new();
//! let scope = deps.create(std::cell::RefCell::new(0)).unwrap();
//! std::thread::scope(|s| {
//!     s.spawn(|| (0..1_000).for_each(|_| drop(format!("{scope:?}"))));
//!     s.spawn(|| (0..1_000).for_each(|_| drop(format!("{scope:?}"))));
//! });
//! ```
//!
//! # `Deps` cannot be given non-`Send` or non-`Sync` state
//!
//! Every registration method requires `Send + Sync` closures and `bridge` requires `Send + Sync`
//! parents, so nothing that is not thread-safe can be stored in a `Deps`. The only field that
//! needs `unsafe impl Send/Sync for Deps` is `inceptors: HashMap<_, Box<Any>>`, which only ever
//! holds `Arc<Mutex<Inceptor<P1, P2>>>` with `P1, P2: Send + Sync`.
//!
//! `attach` with a closure that captures an `Rc`:
//!
//! ```compile_fail,E0277
//! struct Parent;
//! let shared = std::rc::Rc::new(1);
//! let mut deps = di::Deps::new();
//! deps.attach(move |_: &di::Deps, _: &mut Parent| Ok(*shared));
//! ```
//!
//! `bridge` with an `Rc` parent:
//!
//! ```compile_fail,E0277
//! struct Other;
//! let mut deps = di::Deps::new();
//! deps.bridge(|_: &mut std::rc::Rc<i32>, _: &mut Other| Ok(()));
//! ```
//!
//! `when_ready` with a closure that captures a `Cell` (`Send` but not `Sync`):
//!
//! ```compile_fail,E0277
//! struct Parent;
//! let seen = std::cell::Cell::new(0);
//! let mut deps = di::Deps::new();
//! deps.when_ready(move |_: &di::Deps, _: &mut Parent| {
//!     seen.set(1);
//!     Ok(())
//! });
//! ```
//!
//! `collectable` with a closure that captures an `Rc`:
//!
//! ```compile_fail,E0277
//! let shared = std::rc::Rc::new(1);
//! let mut deps = di::Deps::new();
//! deps.collectable(move |_: &di::Deps| *shared);
//! ```
//!
//! # `di::Result` cannot leave a thread
//!
//! `di::Result<T>` is `Result<T, Box<dyn Error>>` without `Send`, so a creation error cannot be
//! returned from a spawned thread, although the `Scope` itself is (unsoundly) `Send`:
//!
//! ```compile_fail,E0277
//! struct Parent;
//! let deps = std::sync::Arc::new(di::Deps::new());
//! let handle = std::thread::spawn(move || deps.create(Parent));
//! ```
//!
//! Returning only the `Scope` compiles:
//!
//! ```
//! struct Parent;
//! let deps = std::sync::Arc::new(di::Deps::new());
//! let handle = std::thread::spawn(move || deps.create(Parent).ok());
//! assert!(handle.join().unwrap().is_some());
//! ```
