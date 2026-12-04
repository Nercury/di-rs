//! Thread probes on the builder's mode-parameter sketch, extended by 88 lines (see src/lib.rs).
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use evo_threads::{Builder, Islands, Local, Mode, Registry, Scope, Shared};

fn assert_send<T: Send>() {}
fn assert_sync<T: Sync>() {}

/// T1. The plan's first thread case: a registry shared across threads, islands stay local.
#[test]
fn t1_islands_registry_is_shared_and_children_need_not_be_send() {
    assert_send::<Registry<Islands>>();
    assert_sync::<Registry<Islands>>();

    let mut builder = Builder::<Islands>::new();
    // A `Send + Sync` constructor that builds a `!Send` child.
    builder.attach(|_, number: &mut u32| Rc::new(Cell::new(*number)));
    let registry = builder.build();
    let totals: Vec<u32> = std::thread::scope(|threads| {
        let workers: Vec<_> = (1..=4u32)
            .map(|n| {
                let registry = &registry;
                threads.spawn(move || {
                    let scope = registry.create(n);
                    (*scope) * 10 + scope.child_count() as u32
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().unwrap()).collect()
    });
    assert_eq!(totals, [11, 21, 31, 41]);
}

/// T2. One registration function for every mode.
struct Counted(#[allow(dead_code)] u32);

fn register_everywhere<M: Mode>(builder: &mut Builder<M>, made: Arc<AtomicU32>) {
    builder.attach_send(move |_, number: &mut u32| {
        *number += 1;
        made.fetch_add(1, Ordering::Relaxed);
        Counted(*number)
    });
}

#[test]
fn t2_one_registration_function_serves_every_mode() {
    let made = Arc::new(AtomicU32::new(0));
    let mut local = Builder::<Local>::new();
    register_everywhere(&mut local, made.clone());
    let mut shared = Builder::<Shared>::new();
    register_everywhere(&mut shared, made.clone());
    let mut islands = Builder::<Islands>::new();
    register_everywhere(&mut islands, made.clone());

    assert_eq!(*local.build().create(1u32), 2);
    assert_eq!(*islands.build().create(1u32), 2);
    let scope = shared.build().create(1u32);
    let moved = std::thread::spawn(move || *scope).join().unwrap();
    assert_eq!(moved, 2);
    assert_eq!(made.load(Ordering::Relaxed), 3);
}

/// T3. What the direction costs outside di: a parent with hook lists and a stateful mod, made
/// sendable. The parent's hooks become `+ Send`, and the mod's shared counter becomes
/// `Arc<AtomicU32>`: the count is shared between two hooks inside the window and the child in
/// the scope, so it needs shared ownership, and across threads that is `Arc` plus atomics.
mod sendable_editor {
    use super::*;

    pub struct Window {
        pub size: (u32, u32),
        resize_hooks: Vec<Box<dyn FnMut(u32, u32) + Send>>,
        render_hooks: Vec<Box<dyn Fn(&mut String) + Send>>,
    }

    impl Window {
        pub fn new() -> Window {
            Window { size: (800, 600), resize_hooks: Vec::new(), render_hooks: Vec::new() }
        }
        pub fn on_resize(&mut self, hook: impl FnMut(u32, u32) + Send + 'static) {
            self.resize_hooks.push(Box::new(hook));
        }
        pub fn on_render(&mut self, hook: impl Fn(&mut String) + Send + 'static) {
            self.render_hooks.push(Box::new(hook));
        }
        pub fn resize(&mut self, width: u32, height: u32) {
            self.size = (width, height);
            for hook in &mut self.resize_hooks {
                hook(width, height);
            }
        }
        pub fn render(&self) -> String {
            let mut out = format!("{}x{}", self.size.0, self.size.1);
            for hook in &self.render_hooks {
                hook(&mut out);
            }
            out
        }
    }

    pub struct Logger {
        pub resizes: Arc<AtomicU32>,
    }

    pub fn register<M: Mode>(builder: &mut Builder<M>) {
        builder.attach_send(|_, window: &mut Window| {
            let resizes = Arc::new(AtomicU32::new(0));
            let counted = resizes.clone();
            window.on_resize(move |_, _| {
                counted.fetch_add(1, Ordering::Relaxed);
            });
            let shown = resizes.clone();
            window.on_render(move |out| out.push_str(&format!(" resizes={}", shown.load(Ordering::Relaxed))));
            Logger { resizes }
        });
    }
}

#[test]
fn t3_a_sendable_window_needs_send_hooks_and_arc_state() {
    use sendable_editor::{Window, register};
    assert_send::<Scope<Window, Shared>>();
    let mut builder = Builder::<Shared>::new();
    register(&mut builder);
    let registry = builder.build();
    let mut window = registry.create(Window::new());
    window.resize(1, 2);
    let rendered = std::thread::spawn(move || {
        window.resize(3, 4);
        window.render()
    })
    .join()
    .unwrap();
    assert_eq!(rendered, "3x4 resizes=2");

    // The same crate serves a single-threaded app, which then pays for the atomics and the
    // `Send` bounds on its hooks although nothing crosses a thread.
    let mut builder = Builder::<Local>::new();
    register(&mut builder);
    let mut window = builder.build().create(Window::new());
    window.resize(5, 6);
    assert_eq!(window.render(), "5x6 resizes=1");
}

/// T4. The plan's island hypothesis on this direction: the scenario's logger exactly as built
/// (Rc<Cell> shared between two boxed hooks and the child), in a registry shared by threads.
/// Nothing in the window or the mod is Send; each window lives and dies on its own thread.
mod island_editor {
    use super::*;

    pub struct Window {
        pub size: (u32, u32),
        resize_hooks: Vec<Box<dyn FnMut(u32, u32)>>,
        render_hooks: Vec<Box<dyn Fn(&mut String)>>,
    }

    impl Window {
        pub fn new() -> Window {
            Window { size: (800, 600), resize_hooks: Vec::new(), render_hooks: Vec::new() }
        }
        pub fn on_resize(&mut self, hook: impl FnMut(u32, u32) + 'static) {
            self.resize_hooks.push(Box::new(hook));
        }
        pub fn on_render(&mut self, hook: impl Fn(&mut String) + 'static) {
            self.render_hooks.push(Box::new(hook));
        }
        pub fn resize(&mut self, width: u32, height: u32) {
            self.size = (width, height);
            for hook in &mut self.resize_hooks {
                hook(width, height);
            }
        }
        pub fn render(&self) -> String {
            let mut out = format!("{}x{}", self.size.0, self.size.1);
            for hook in &self.render_hooks {
                hook(&mut out);
            }
            out
        }
    }

    pub struct Logger {
        #[allow(dead_code)]
        pub resizes: Rc<Cell<u32>>,
    }

    pub fn register(builder: &mut Builder<Islands>) {
        builder.attach(|_, window: &mut Window| {
            let resizes = Rc::new(Cell::new(0));
            let counted = resizes.clone();
            window.on_resize(move |_, _| counted.set(counted.get() + 1));
            let shown = resizes.clone();
            window.on_render(move |out| out.push_str(&format!(" resizes={}", shown.get())));
            Logger { resizes }
        });
    }
}

#[test]
fn t4_islands_keep_rc_state_and_plain_hooks() {
    use island_editor::{Window, register};
    let mut builder = Builder::<Islands>::new();
    register(&mut builder);
    let registry = builder.build();
    let rendered: Vec<String> = std::thread::scope(|threads| {
        let workers: Vec<_> = (1..=3u32)
            .map(|n| {
                let registry = &registry;
                threads.spawn(move || {
                    let mut window = registry.create(Window::new());
                    for _ in 0..n {
                        window.resize(n, n);
                    }
                    window.render()
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().unwrap()).collect()
    });
    assert_eq!(rendered, ["1x1 resizes=1", "2x2 resizes=2", "3x3 resizes=3"]);
}
