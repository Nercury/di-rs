//! Thread probes on attach-components with a mode parameter (evo::mode).
use std::cell::Cell;
use std::rc::Rc;

use evo::mode::{Local, Mode, Registry, Scope, Shared};

fn assert_send<T: Send>() {}
fn assert_sync<T: Sync>() {}

/// The base crate's side: a plain parent, events, and behaviour on the scope, generic over mode.
pub struct Window {
    pub size: (u32, u32),
}
pub struct Resized;
pub struct Render {
    pub out: String,
}

pub trait WindowOps {
    fn resize(&mut self, width: u32, height: u32);
    fn render(&mut self) -> String;
}

impl<M: Mode> WindowOps for Scope<Window, M> {
    fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        self.emit(&mut Resized);
    }
    fn render(&mut self) -> String {
        let mut render = Render { out: format!("{}x{}", self.size.0, self.size.1) };
        self.emit(&mut render);
        render.out
    }
}

/// The mod crate's side: the logger's state is a plain struct, exactly as in the built scenario.
/// One registration function serves every mode; nothing in it is `Arc` or atomic.
pub struct Logger {
    pub resizes: u32,
}

pub fn register_logger<M: Mode>(registry: &mut Registry<M>) {
    registry
        .attach_send(|_, _: &mut Window| Logger { resizes: 0 })
        .on_send(|_, logger, _: &mut Resized| logger.resizes += 1)
        .on_send(|_, logger, render: &mut Render| render.out.push_str(&format!(" resizes={}", logger.resizes)));
}

#[test]
fn t1_one_plain_struct_mod_serves_both_modes() {
    // Shared: the registry is shared by threads, a scope moves to another thread and is used there.
    assert_send::<Registry<Shared>>();
    assert_sync::<Registry<Shared>>();
    assert_send::<Scope<Window, Shared>>();

    let mut registry = Registry::<Shared>::new();
    register_logger(&mut registry);
    let rendered: Vec<String> = std::thread::scope(|threads| {
        let workers: Vec<_> = (1..=4u32)
            .map(|n| {
                let registry = &registry;
                threads.spawn(move || {
                    let mut window = registry.create(Window { size: (0, 0) });
                    window.resize(n, n);
                    std::thread::spawn(move || {
                        window.resize(n * 10, n * 10);
                        window.render()
                    })
                    .join()
                    .unwrap()
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().unwrap()).collect()
    });
    assert_eq!(rendered, ["10x10 resizes=2", "20x20 resizes=2", "30x30 resizes=2", "40x40 resizes=2"]);

    // Local: the same registration function, and next to it a mod that is not thread-safe.
    let mut registry = Registry::<Local>::new();
    register_logger(&mut registry);
    let seen = Rc::new(Cell::new(0));
    let s = seen.clone();
    registry
        .attach(move |_, _: &mut Window| s.clone())
        .on(|_, seen: &mut Rc<Cell<u32>>, _: &mut Resized| seen.set(seen.get() + 1));
    let mut window = registry.create(Window { size: (0, 0) });
    window.resize(1, 1);
    assert_eq!(window.render(), "1x1 resizes=1");
    assert_eq!(seen.get(), 1);
}

#[test]
fn t2_layout_and_what_local_pays() {
    // Same layout in both modes; Local holds an Rc (no atomics), Shared an Arc.
    println!(
        "MODES components: size_of Scope<Window, Local>={} Scope<Window, Shared>={} Registry<Local>={} Registry<Shared>={}",
        size_of::<Scope<Window, Local>>(),
        size_of::<Scope<Window, Shared>>(),
        size_of::<Registry<Local>>(),
        size_of::<Registry<Shared>>()
    );
    assert_eq!(size_of::<Scope<Window, Local>>(), size_of::<Scope<Window, Shared>>());
}
