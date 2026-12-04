//! Uniform audit harness, adapter for the `di` crate at the repository root.
//!
//! A port of `../final-audit/harness/src/main.rs`, the adapter of research/attach, line by line:
//! the same workloads under the same names, built on the same harness
//! (`../audit/common/common.rs`: allocator, calibration, timing protocol, hand-written floor).
//! What differs is what the move changed: emits go through the context
//! (`cx.emit::<E>(&scope, ..)`), a child is found with `Scope::child::<C>(&scope)`, and the
//! scenario crates are the ones of this directory, whose test sink is `Send + Sync`.
//!
//! `campaign.ps1` builds this and the adapter of research/attach and runs them in turns, so that
//! every number of the crate sits beside one of the research build from the same session.
//! Arguments: `--sys` | `--pool`, `--priming N`, `--spin` | `--park`, and workload names to select.

// `rustfmt::skip`: the file belongs to the earlier audit; formatting this workspace must not
// touch it.
#[rustfmt::skip]
#[path = "../../../audit/common/common.rs"]
mod common;

use std::fmt::Write as _;
use std::hint::black_box;

use common::size_of_round;
use di::{Builder, Cx, Event, EventMut, Registry, Scope};
use editor_core::{Theme, Window, WindowOps};
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

#[global_allocator]
static ALLOC: common::Alloc = common::Alloc;

const C: &str = "crate";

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

/// The Window value around a title that was allocated before: `Window::new` takes the `String`.
#[inline(always)]
fn window(title: String) -> Window {
    Window::new(title)
}

fn open(cx: Cx<'_>, title: String) -> Scope<Window> {
    cx.create(window(title))
}

/// The hand-written floor of research/attach (`measure/src/main.rs`, `Plain`), as its adapter has it.
struct Plain {
    _clock: Clock,
    bar: StatusBar,
    logger: Logger,
    window: Window,
}

impl Plain {
    fn new(mut window: Window) -> Plain {
        window.theme = Theme::Dark;
        let logger = Logger::new(None);
        let mut bar = StatusBar::new(None);
        bar.segments.push("clock".to_string());
        Plain { _clock: Clock::new(None), bar, logger, window }
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.window.size = (width, height);
        self.logger.resizes += 1;
    }

    fn render(&self) -> String {
        let mut out = String::with_capacity(64);
        self.render_into(&mut out);
        out
    }

    fn render_into(&self, out: &mut String) {
        let theme = match self.window.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let _ = write!(out, "{} {}x{} {theme}", self.window.title, self.window.size.0, self.window.size.1);
        let _ = write!(out, " resizes={}", self.logger.resizes);
        out.push(' ');
        self.bar.render_into(out);
    }
}

struct Small(#[allow(dead_code)] u64);

// ------------------------------------------------------------------ emits

/// A small parent for the emit workloads.
struct Probe {
    seed: u64,
}

enum Sum {}
impl Event for Sum {
    type Parent = Probe;
    type Args<'a> = u64;
}

enum SumMut {}
impl EventMut for SumMut {
    type Parent = Probe;
    type Args<'a> = u64;
}

struct Part<const N: usize>(u64);

fn part<const N: usize>(builder: &mut Builder, hooked: bool) {
    let attached = builder.attach(|_, probe: &mut Probe| Part::<N>(probe.seed + N as u64));
    if hooked {
        attached
            .on::<Sum>(|_, probe, part, sum| *sum += probe.seed + part.0)
            .on_mut::<SumMut>(|_, probe, part, sum| *sum += probe.seed + part.0);
    }
}

/// Three mods of `Probe` with a child each; the first `hooks` of them hook both events.
fn probe_registry(hooks: usize) -> Registry {
    let mut builder = Builder::new();
    part::<1>(&mut builder, hooks > 0);
    part::<2>(&mut builder, hooks > 1);
    part::<3>(&mut builder, hooks > 2);
    builder.build()
}

/// Eight mods of `Probe` with a child each; only the last hooks the events.
fn slot7_registry() -> Registry {
    let mut builder = Builder::new();
    part::<1>(&mut builder, false);
    part::<2>(&mut builder, false);
    part::<3>(&mut builder, false);
    part::<4>(&mut builder, false);
    part::<5>(&mut builder, false);
    part::<6>(&mut builder, false);
    part::<7>(&mut builder, false);
    part::<8>(&mut builder, true);
    builder.build()
}

fn emits(h: &common::Harness) {
    for hooks in [0usize, 1, 3] {
        let registry = probe_registry(hooks);
        let cx = registry.cx();
        let mut probe = cx.create(Probe { seed: 1 });
        let mut sum = 0u64;
        h.bench(&format!("emit-{hooks}"), |_| black_box(cx).emit::<Sum>(black_box(&probe), &mut sum));
        h.bench(&format!("emitmut-{hooks}"), |_| black_box(cx).emit_mut::<SumMut>(black_box(&mut probe), &mut sum));
        black_box(sum);
    }
    {
        let mut builder = Builder::new();
        part::<1>(&mut builder, false);
        builder.on::<Sum>(|_, probe, sum| *sum += probe.seed);
        let registry = builder.build();
        let cx = registry.cx();
        let probe = cx.create(Probe { seed: 1 });
        let mut sum = 0u64;
        h.bench("emit-bare1", |_| black_box(cx).emit::<Sum>(black_box(&probe), &mut sum));
        black_box(sum);
    }
    {
        let registry = slot7_registry();
        let cx = registry.cx();
        let probe = cx.create(Probe { seed: 1 });
        let mut sum = 0u64;
        h.bench("emit-slot7", |_| black_box(cx).emit::<Sum>(black_box(&probe), &mut sum));
        black_box(sum);
    }
    // The same sum written by hand: what one "hook" does without any dispatch.
    {
        let seed = black_box(1u64);
        let parts = black_box([2u64, 3, 4]);
        let mut sum = 0u64;
        h.bench("emit-plain3", |_| {
            let parts = black_box(&parts);
            sum += seed + parts[0];
            sum += seed + parts[1];
            sum += seed + parts[2];
        });
        black_box(sum);
    }
}

fn main() {
    let (h, _blocks) = common::start(C);
    common::floor_workloads(&h);

    let m0 = registry(false, false, false, true);
    let m1 = registry(true, false, false, false);
    let m2 = registry(false, true, false, false);
    let m3 = registry(false, false, true, true);
    let m4 = h.registration(|| registry(true, true, true, true));
    let empty = Builder::new().build();
    let (cx0, cx1, cx2, cx3, cx4, cxe) = (m0.cx(), m1.cx(), m2.cx(), m3.cx(), m4.cx(), empty.cx());

    h.create("m0", |title| open(black_box(cx0), title));
    h.create("m1", |title| open(black_box(cx1), title));
    h.create("m2", |title| open(black_box(cx2), title));
    h.create("m3", |title| open(black_box(cx3), title));
    h.create("m4", |title| open(black_box(cx4), title));
    h.create("plain", |title| Plain::new(window(title)));
    h.create("bare-window", window);
    h.create("m0-empty-registry", |title| open(black_box(cxe), title));
    h.bench_batched("unmodded-small", || 7u64, |value| black_box(cx4).create(Small(value)));
    h.bench_batched("unmodded-small-bare", || 7u64, Small);

    h.sizes(size_of::<Scope<Window>>(), size_of::<Window>(), size_of::<Plain>());
    println!(
        "AUDITSIZE2 {C} logger_bytes={} statusbar_scope_bytes={} clock_bytes={} registry_bytes={} cx_bytes={}",
        size_of::<Logger>(),
        size_of::<Scope<StatusBar>>(),
        size_of::<Clock>(),
        size_of::<Registry>(),
        size_of::<Cx<'_>>()
    );

    let mut plain = Plain::new(window("main".to_string()));
    let mut win = open(cx4, "main".to_string());
    h.bench("plain-resize", |i| {
        let (width, height) = size_of_round(i);
        black_box(&mut plain).resize(width, height);
    });
    h.bench("di-resize", |i| {
        let (width, height) = size_of_round(i);
        black_box(&mut win).resize(black_box(cx4), width, height);
    });
    h.bench("plain-render", |_| {
        black_box(black_box(&plain).render());
    });
    h.bench("di-render", |_| {
        black_box(black_box(&win).render(black_box(cx4)));
    });
    h.bench("plain-use", |i| {
        let (width, height) = size_of_round(i);
        plain.resize(width, height);
        black_box(plain.render());
    });
    h.bench("di-use", |i| {
        let (width, height) = size_of_round(i);
        win.resize(cx4, width, height);
        black_box(win.render(cx4));
    });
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
        win.resize(cx4, width, height);
        buffer.clear();
        win.render_into(cx4, &mut buffer);
        black_box(buffer.len());
    });
    h.bench("di-access", |_| {
        black_box(Scope::child::<Logger>(black_box(&win)).map(|logger| logger.resizes));
    });
    h.bench("access-2nd", |_| {
        black_box(Scope::child::<Scope<StatusBar>>(black_box(&win)).map(|bar| bar.segments.len()));
    });
    h.bench("access-missing", |_| {
        black_box(Scope::child::<Clock>(black_box(&win)).map(|clock| clock.ticks));
    });
    emits(&h);
    // The drop on its own: the create is part of building the input. Last, because holding 1024
    // scopes alive at once moves the system heap into another state.
    h.bench_batched("m4-drop", || open(cx4, String::from("main")), drop);
    h.bench_batched("plain-drop", || Plain::new(window(String::from("main"))), drop);
    println!("AUDITRENDER {C} di=`{}` plain=`{}`", win.render(cx4), plain.render());
    h.finish();
}
