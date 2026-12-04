//! One mod crate for every thread mode, through the registration trait of this probe's library.

use std::thread;

use di::{Builder, Cx, Erased, Event, EventMut, Islands, Mode, Rides, Scope, Sendable};
use modes_probe::{Attach, Registrar};

struct Window {
    title: String,
}

enum Resized {}
impl EventMut for Resized {
    type Parent = Window;
    type Args<'a> = ();
}

enum Render {}
impl Event for Render {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

struct Logger {
    resizes: u32,
}

/// A portable mod crate: no mode in its signature, one bound that names its child.
fn register_logger<R: Registrar>(registrar: &mut R)
where
    Logger: Rides<R::Child>,
{
    registrar
        .attach(|_, _: &mut Window| Logger { resizes: 0 })
        .on_mut::<Resized>(|_, _, logger, ()| logger.resizes += 1)
        .on::<Render>(|_, _, logger, out| out.push_str(&format!(" resizes={}", logger.resizes)));
}

fn use_it<M: Mode>(cx: Cx<'_, M>, window: &mut Scope<Window, M::Child>) -> String
where
    M::Child: Erased,
{
    window.emit_mut::<Resized>(cx, &mut ());
    let mut out = window.title.clone();
    window.emit::<Render>(cx, &mut &mut out);
    out
}

#[test]
fn g1_one_registration_function_serves_every_mode() {
    let mut local = Builder::new();
    register_logger(&mut local);
    let local = local.build();
    let mut window = local.cx().create(Window { title: "local".to_string() });
    assert_eq!(use_it(local.cx(), &mut window), "local resizes=1");

    let mut islands = Builder::<Islands>::in_mode();
    register_logger(&mut islands);
    let islands = islands.build();
    let islands = &islands;
    let rendered = thread::scope(|threads| {
        threads
            .spawn(move || {
                let mut window = islands.cx().create(Window { title: "island".to_string() });
                use_it(islands.cx(), &mut window)
            })
            .join()
            .unwrap()
    });
    assert_eq!(rendered, "island resizes=1");

    let mut sendable = Builder::<Sendable>::in_mode();
    register_logger(&mut sendable);
    let sendable = sendable.build();
    let sendable = &sendable;
    let mut window = sendable.cx().create(Window { title: "moving".to_string() });
    assert_eq!(use_it(sendable.cx(), &mut window), "moving resizes=1");
    let rendered = thread::scope(|threads| threads.spawn(move || use_it(sendable.cx(), &mut window)).join().unwrap());
    assert_eq!(rendered, "moving resizes=2");
}
