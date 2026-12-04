//! Uniform audit harness, adapter for attach-embedded-slot.

#[path = "../../common/common.rs"]
mod common;

use std::hint::black_box;

use common::size_of_round;
use di::{Host, Registry, Slot};
use editor_core::probe::DropNote;
use editor_core::{DEFAULT_SIZE, Theme, Window, open_window};
use mod_logger::Logger;
use plain::Editor;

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

fn open(registry: &Registry, title: String) -> Window {
    open_window(registry, title)
}

/// A parent type nobody mods: 8 bytes of payload plus its (erased) slot.
struct Small {
    mods: Slot,
    #[allow(dead_code)]
    value: u64,
}

impl Host for Small {
    type Mod = dyn std::any::Any;

    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}

struct SmallBare(#[allow(dead_code)] u64);

fn main() {
    let (h, _blocks) = common::start("embedded-slot");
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
    h.create("plain", |title| Editor::open(title, None));
    // The builder's "floor": a window struct without slot and registry.
    h.create("bare-window", |title| plain::Window {
        title,
        size: DEFAULT_SIZE,
        theme: Theme::Light,
        dropped: DropNote::none(),
    });
    h.create("m0-empty-registry", |title| open(black_box(&empty), title));
    h.bench_batched("unmodded-small", || 7u64, |value| black_box(&m4).build(|mods| Small { mods, value }));
    h.bench_batched("unmodded-small-bare", || 7u64, SmallBare);

    h.sizes(size_of::<Window>(), size_of::<Window>(), size_of::<Editor>());
    println!(
        "AUDITSIZE2 embedded-slot bare_window_bytes={} slot_bytes={} small_bytes={}",
        size_of::<plain::Window>(),
        size_of::<Slot>(),
        size_of::<Small>()
    );

    let mut plain = Editor::open("main", None);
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
    h.bench("di-access", |_| {
        black_box(black_box(&win).get_mod::<Logger>().map(Logger::resizes));
    });
    println!("AUDITRENDER embedded-slot di=`{}` plain=`{}`", win.render(), plain.render());
    h.finish();
}
