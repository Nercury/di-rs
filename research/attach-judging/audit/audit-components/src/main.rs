//! Uniform audit harness, adapter for attach-components.

#[path = "../../common/common.rs"]
mod common;

use std::fmt::Write as _;
use std::hint::black_box;

use common::size_of_round;
use di::{Registry, Scope};
use editor_core::{Theme, Window, WindowOps};
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

#[global_allocator]
static ALLOC: common::Alloc = common::Alloc;

fn registry(theme: bool, logger: bool, statusbar: bool, clock: bool) -> Registry {
    let mut registry = Registry::new();
    if theme {
        mod_theme::register(&mut registry);
    }
    if logger {
        mod_logger::register(&mut registry, None);
    }
    if statusbar {
        mod_statusbar::register(&mut registry, None);
    }
    if clock {
        mod_clock::register(&mut registry, None);
    }
    registry
}

fn open(registry: &Registry, title: String) -> Scope<Window> {
    registry.create(Window::new(title))
}

/// The builder's own hand-written floor (measure/src/plain.rs), copied.
pub struct Plain {
    clock: Clock,
    bar: StatusBar,
    logger: Logger,
    window: Window,
}

impl Plain {
    pub fn new(mut window: Window) -> Plain {
        window.theme = Theme::Dark;
        let logger = Logger::new(None);
        let mut bar = StatusBar::new(None);
        bar.segments.push("clock".to_string());
        let clock = Clock::new(None);
        Plain { clock, bar, logger, window }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.window.size = (width, height);
        self.logger.resizes += 1;
    }

    pub fn render(&mut self) -> String {
        let theme = match self.window.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let mut out = String::with_capacity(64);
        let _ = write!(out, "{} {}x{} {theme}", self.window.title, self.window.size.0, self.window.size.1);
        let _ = write!(out, " resizes={}", self.logger.resizes);
        out.push(' ');
        self.clock.refreshes += 1;
        out.push_str("status[");
        for (index, segment) in self.bar.segments.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(segment);
        }
        out.push(']');
        out
    }
}

struct Small(#[allow(dead_code)] u64);

fn main() {
    let (h, _blocks) = common::start("components");
    common::floor_workloads(&h);

    let m0 = registry(false, false, false, true);
    let m1 = registry(true, false, false, false);
    let m2 = registry(false, true, false, false);
    let m3 = registry(false, false, true, true);
    let m4 = h.registration(|| registry(true, true, true, true));
    let empty = Registry::new();

    h.create("m0", |title| open(black_box(&m0), title));
    h.create("m1", |title| open(black_box(&m1), title));
    h.create("m2", |title| open(black_box(&m2), title));
    h.create("m3", |title| open(black_box(&m3), title));
    h.create("m4", |title| open(black_box(&m4), title));
    h.create("plain", |title| Plain::new(Window::new(title)));
    h.create("bare-window", |title| Window::new(title));
    h.create("m0-empty-registry", |title| open(black_box(&empty), title));
    h.bench_batched("unmodded-small", || 7u64, |value| black_box(&m4).create(Small(value)));
    h.bench_batched("unmodded-small-bare", || 7u64, Small);

    h.sizes(size_of::<Scope<Window>>(), size_of::<Window>(), size_of::<Plain>());

    let mut plain = Plain::new(Window::new("main"));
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
        black_box(black_box(&mut plain).render());
    });
    h.bench("di-render", |_| {
        black_box(black_box(&mut win).render());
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
    h.bench("di-access", |_| {
        black_box(black_box(&win).get::<Logger>().map(|logger| logger.resizes));
    });
    println!("AUDITRENDER components di=`{}` plain=`{}`", win.render(), plain.render());
    h.finish();
}
