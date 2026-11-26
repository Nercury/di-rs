//! Check 3: which scope owns a bridge child, and whether it can outlive one of its parents.
//!
//! The bridge child is built inside the shared constructor of whichever parent is created second
//! (`di/src/deps.rs:280-293`) and lands in that parent's `Scope` children. The first parent's
//! scope only holds a `Destructor` that removes it from the inceptor; nothing tears down the
//! children that were built from it.

use std::sync::Arc;

use di::Deps;

use crate::model::{A, B, C, Log, Probe};

pub fn run() {
    owner_and_lifetime();
    unit_bridge_side_effects_survive();
}

fn deps_with_bridge(log: &Log) -> Deps {
    let mut deps = Deps::new();
    let log = log.clone();
    deps.bridge(move |a: &mut A, b: &mut B| {
        Ok(C::new(format!("c({},{})", a.name(), b.name()), &log))
    });
    deps
}

fn owner_and_lifetime() {
    // A created first, B second, the A scope dropped first.
    let log = Log::new();
    let deps = deps_with_bridge(&log);
    let a = deps.create(A::new("a", &log)).expect("create A");
    let b = deps.create(B::new("b", &log)).expect("create B");
    log.drain();
    drop(a);
    let after_first = log.drain();
    let c_alive = !after_first.iter().any(|e| e.starts_with("drop c("));
    drop(b);
    let after_second = log.drain();
    println!(
        "RESULT check3.a-then-b.drop-a-first: dropping Scope<A> -> {after_first:?} (C still alive: \
         {c_alive}); then dropping Scope<B> -> {after_second:?}"
    );

    // A created first, B second, the B scope dropped first.
    let log = Log::new();
    let deps = deps_with_bridge(&log);
    let a = deps.create(A::new("a", &log)).expect("create A");
    let b = deps.create(B::new("b", &log)).expect("create B");
    log.drain();
    drop(b);
    let after_first = log.drain();
    drop(a);
    let after_second = log.drain();
    println!(
        "RESULT check3.a-then-b.drop-b-first: dropping Scope<B> -> {after_first:?}; then dropping \
         Scope<A> -> {after_second:?}"
    );

    // B created first, A second: ownership follows creation order, not the type roles.
    let log = Log::new();
    let deps = deps_with_bridge(&log);
    let b = deps.create(B::new("b", &log)).expect("create B");
    let a = deps.create(A::new("a", &log)).expect("create A");
    log.drain();
    drop(b);
    let after_first = log.drain();
    drop(a);
    let after_second = log.drain();
    println!(
        "RESULT check3.b-then-a.drop-b-first: dropping Scope<B> -> {after_first:?}; then dropping \
         Scope<A> -> {after_second:?}"
    );
}

/// The repository's `examples/bridge.rs` pattern: a unit bridge that installs a listener into the
/// window which calls the logger's function. The bridge returns `()`, so there is no child to
/// drop; its effect on the first parent stays after the second parent's scope is gone.
struct Window {
    listeners: Vec<Box<dyn Fn(i32, i32) + Send + Sync>>,
}

struct Logger {
    log_fn: Arc<dyn Fn(&str) + Send + Sync>,
    _probe: Probe,
}

fn unit_bridge_side_effects_survive() {
    let log = Log::new();
    let mut deps = Deps::new();
    deps.bridge(|window: &mut Window, logger: &mut Logger| {
        let log_fn = logger.log_fn.clone();
        window
            .listeners
            .push(Box::new(move |w, h| log_fn(&format!("resized to {w}x{h}"))));
        Ok(())
    });
    let mut window = deps
        .create(Window {
            listeners: Vec::new(),
        })
        .expect("create Window");
    let calls = log.clone();
    let logger = deps
        .create(Logger {
            log_fn: Arc::new(move |msg: &str| calls.push(format!("logged {msg}"))),
            _probe: Probe::new("logger", &log),
        })
        .expect("create Logger");
    let resize = |window: &mut di::Scope<Window>, w, h| {
        let guard = window.lock().expect("lock window");
        for listener in &guard.listeners {
            listener(w, h);
        }
    };
    resize(&mut window, 1, 1);
    drop(logger);
    resize(&mut window, 2, 2);
    println!(
        "RESULT check3.unit-bridge-effect: events {:?} (the Logger value was dropped, the listener \
         the bridge installed into Window still calls its function)",
        log.drain()
    );
}
