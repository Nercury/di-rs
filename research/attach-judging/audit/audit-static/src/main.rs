//! Uniform audit harness, adapter for attach-static.

#[path = "../../common/common.rs"]
mod common;

use std::fmt::Write as _;
use std::hint::black_box;

use common::size_of_round;
use core::{OpenWindow, Sink, Theme, Window};
use di::{Create, Registry};
use mod_clock::Clock;
use mod_logger::ResizeLog;
use mod_statusbar::StatusBar;

#[global_allocator]
static ALLOC: common::Alloc = common::Alloc;

/// The Window value around a title that was allocated before.
#[inline(always)]
fn window(title: String) -> Window {
    let mut window = Window::new("");
    window.title = title;
    window
}

/// The builder's own hand-written floor (measure/src/main.rs, `plain::All`), copied.
#[derive(Default)]
pub struct Config {
    pub logger_sink: Option<Sink>,
    pub status_bar_log: Option<Sink>,
    pub clock_log: Option<Sink>,
}

#[allow(dead_code)]
pub struct All {
    pub clock: Clock,
    pub status_bar: StatusBar,
    pub log: ResizeLog,
    pub window: Window,
}

fn bar_with_clock(config: &Config) -> (StatusBar, Clock) {
    let mut status_bar = StatusBar::new(config.status_bar_log.clone());
    status_bar.segments.push("clock".to_string());
    (status_bar, Clock::new(config.clock_log.clone()))
}

pub fn all(config: &Config, mut window: Window) -> All {
    window.theme = Theme::Dark;
    let log = ResizeLog::new(config.logger_sink.clone());
    let (status_bar, clock) = bar_with_clock(config);
    All { clock, status_bar, log, window }
}

impl All {
    pub fn resize(&mut self, width: u32, height: u32) {
        self.window.size = (width, height);
        self.log.resizes += 1;
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        self.window.render_frame(&mut out);
        let _ = write!(out, " resizes={}", self.log.resizes);
        self.status_bar.render(&mut out);
        out
    }
}

struct Small(#[allow(dead_code)] u64);

fn main() {
    let (h, _blocks) = common::start("static");
    common::floor_workloads(&h);

    let m0 = Registry::new().with(core::register()).with(di::parent::<StatusBar>()).with(mod_clock::register(None));
    let m1 = Registry::new().with(core::register()).with(mod_theme::register());
    let m2 = Registry::new().with(core::register()).with(mod_logger::register(None));
    let m3 = Registry::new().with(core::register()).with(mod_statusbar::register(None)).with(mod_clock::register(None));
    let m4 = h.registration(|| {
        Registry::new()
            .with(core::register())
            .with(mod_theme::register())
            .with(mod_logger::register(None))
            .with(mod_statusbar::register(None))
            .with(mod_clock::register(None))
            .with(di::parent::<Small>())
    });
    let empty = Registry::new().with(core::register());
    let config = Config::default();

    h.create("m0", |title| core::open(black_box(&m0), window(title)));
    h.create("m1", |title| core::open(black_box(&m1), window(title)));
    h.create("m2", |title| core::open(black_box(&m2), window(title)));
    h.create("m3", |title| core::open(black_box(&m3), window(title)));
    h.create("m4", |title| core::open(black_box(&m4), window(title)));
    h.create("plain", |title| all(black_box(&config), window(title)));
    h.create("bare-window", window);
    h.create("m0-empty-registry", |title| core::open(black_box(&empty), window(title)));
    h.bench_batched("unmodded-small", || 7u64, |value| black_box(&m4).create(Small(value)));
    h.bench_batched("unmodded-small-bare", || 7u64, Small);

    let mut plain = all(&config, window("main".to_string()));
    let mut win = core::open(&m4, window("main".to_string()));
    h.sizes(size_of_val(&win), size_of::<Window>(), size_of::<All>());
    println!("AUDITSIZE2 static registry_bytes={} children_bytes={}", size_of_val(&m4), size_of_val(win.parts().1));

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
    h.bench("di-access", |_| {
        black_box(black_box(&win).child::<ResizeLog, _>().resizes);
    });
    println!("AUDITRENDER static di=`{}` plain=`{}`", win.render(), plain.render());
    h.finish();
}
