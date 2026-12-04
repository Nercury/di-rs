//! Uniform audit harness, adapter for attach-lean-erased.

#[path = "../../common/common.rs"]
mod common;

use std::fmt::Write as _;
use std::hint::black_box;

use common::size_of_round;
use core::{Theme, Window};
use di::{Builder, Registry, Scope};
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

#[global_allocator]
static ALLOC: common::Alloc = common::Alloc;

fn registry(theme: bool, logger: bool, statusbar: bool, clock: bool) -> Registry {
    let mut builder = Builder::new();
    if theme {
        mod_theme::register(&mut builder);
    }
    if logger {
        mod_logger::register(&mut builder, None);
    }
    if statusbar {
        mod_statusbar::register(&mut builder, None);
    }
    if clock {
        mod_clock::register(&mut builder, None);
    }
    builder.build()
}

/// The Window value around a title that was allocated before.
#[inline(always)]
fn window(title: String) -> Window {
    let mut window = Window::new("");
    window.title = title;
    window
}

fn open(registry: &Registry, title: String) -> Scope<Window> {
    registry.create(window(title))
}

/// The builder's own hand-written floor (measure/src/main.rs), copied.
struct Plain {
    _clock: Clock,
    status: StatusBar,
    resizes: u32,
    window: Window,
}

impl Plain {
    fn new(mut window: Window) -> Plain {
        window.theme = Theme::Dark;
        let mut status = StatusBar::new(None);
        status.segments.push("clock".to_string());
        Plain { _clock: Clock::new(None), status, resizes: 0, window }
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.window.resize(width, height);
        self.resizes += 1;
    }

    fn render_into(&self, out: &mut String) {
        self.window.render_into(out);
        let _ = write!(out, " resizes={}", self.resizes);
        out.push_str(" status[");
        for (index, segment) in self.status.segments.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(segment);
        }
        out.push(']');
    }

    /// Mirrors `Window::render`: a new String, grown as needed.
    fn render(&self) -> String {
        let mut out = String::new();
        self.render_into(&mut out);
        out
    }
}

struct Small(#[allow(dead_code)] u64);

fn main() {
    let (h, _blocks) = common::start("lean-erased");
    common::floor_workloads(&h);

    let m0 = registry(false, false, false, true);
    let m1 = registry(true, false, false, false);
    let m2 = registry(false, true, false, false);
    let m3 = registry(false, false, true, true);
    let m4 = h.registration(|| registry(true, true, true, true));
    let empty = Builder::new().build();

    h.create("m0", |title| open(black_box(&m0), title));
    h.create("m1", |title| open(black_box(&m1), title));
    h.create("m2", |title| open(black_box(&m2), title));
    h.create("m3", |title| open(black_box(&m3), title));
    h.create("m4", |title| open(black_box(&m4), title));
    h.create("plain", |title| Plain::new(window(title)));
    h.create("bare-window", window);
    h.create("m0-empty-registry", |title| open(black_box(&empty), title));
    h.bench_batched("unmodded-small", || 7u64, |value| black_box(&m4).create(Small(value)));
    h.bench_batched("unmodded-small-bare", || 7u64, Small);

    h.sizes(size_of::<Scope<Window>>(), size_of::<Window>(), size_of::<Plain>());

    let mut plain = Plain::new(window("main".to_string()));
    let mut win = open(&m4, "main".to_string());
    h.bench("plain-resize", |i| {
        let (width, height) = size_of_round(i);
        black_box(&mut plain).resize(width, height);
    });
    h.bench("di-resize", |i| {
        let (width, height) = size_of_round(i);
        black_box(&mut win).resize(width, height);
    });
    h.bench("plain-render", |_| {
        black_box(black_box(&plain).render());
    });
    h.bench("di-render", |_| {
        black_box(black_box(&win).render());
    });
    h.bench("plain-use", |i| {
        let (width, height) = size_of_round(i);
        plain.resize(width, height);
        black_box(plain.render());
    });
    h.bench("di-use", |i| {
        let (width, height) = size_of_round(i);
        win.resize(width, height);
        black_box(win.render());
    });
    // The builder's own use measurement: rendering into a reused buffer.
    let mut buffer = String::with_capacity(128);
    h.bench("plain-usebuf", |i| {
        let (width, height) = size_of_round(i);
        plain.resize(width, height);
        buffer.clear();
        plain.render_into(&mut buffer);
        black_box(buffer.len());
    });
    h.bench("di-usebuf", |i| {
        let (width, height) = size_of_round(i);
        win.resize(width, height);
        buffer.clear();
        win.render_into(&mut buffer);
        black_box(buffer.len());
    });
    h.bench("di-access", |_| {
        black_box(black_box(&win).child::<Logger>().map(Logger::resizes));
    });
    println!("AUDITRENDER lean-erased di=`{}` plain=`{}`", win.render(), plain.render());
    h.finish();
}
