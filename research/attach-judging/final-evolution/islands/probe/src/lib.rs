//! Islands: several threads share one locked registry; every thread builds, uses and drops its
//! own scopes, which never leave it. Runs against `di-islands`, a copy of the build under test
//! whose registry stores its constructors, hooks and tables as `Send + Sync` (ten changed lines).
//!
//! This library is the small editor the tests share. Its mod keeps state that is neither `Send`
//! nor `Sync`: islands must not ask more of a child than step 1 does.

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::rc::Rc;

use di::{Builder, Cx, Event, EventMut, Scope};

pub struct Window {
    pub title: String,
    pub size: (u32, u32),
}

impl Window {
    pub fn new(title: impl Into<String>) -> Window {
        Window { title: title.into(), size: (800, 600) }
    }
}

pub enum Resized {}
impl EventMut for Resized {
    type Parent = Window;
    type Args<'a> = (u32, u32);
}

pub enum Render {}
impl Event for Render {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

/// A child that is neither `Send` nor `Sync`.
pub struct Counter {
    pub resizes: Rc<Cell<u32>>,
}

/// A plain-struct child, as the scenario's logger is one.
pub struct Logger {
    pub resizes: u32,
}

/// The registrations of this editor. Every closure here is `Send + Sync`: none captures
/// anything. What they build is not.
pub fn register(builder: &mut Builder) {
    builder.attach(|_, window: &mut Window| window.title.push('*'));
    builder
        .attach(|_, _: &mut Window| Counter { resizes: Rc::new(Cell::new(0)) })
        .on_mut::<Resized>(|_, _, counter, _| counter.resizes.set(counter.resizes.get() + 1))
        .on::<Render>(|_, _, counter, out| out.push_str(&format!(" rc={}", counter.resizes.get())));
    builder
        .attach(|_, _: &mut Window| Logger { resizes: 0 })
        .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
        .on::<Render>(|_, _, logger, out| out.push_str(&format!(" resizes={}", logger.resizes)));
}

/// What one island does: a window of its own, resized `rounds` times and rendered.
pub fn island(cx: Cx<'_>, name: &str, rounds: u32) -> String {
    let mut window: Scope<Window> = cx.create(Window::new(name));
    for round in 0..rounds {
        window.size = (round, round);
        window.emit_mut::<Resized>(cx, &mut (round, round));
    }
    let mut out = window.title.clone();
    window.emit::<Render>(cx, &mut &mut out);
    out
}
