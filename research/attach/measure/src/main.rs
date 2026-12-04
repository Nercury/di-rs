//! Measures the editor scenario: what creating one window with its mods and dropping it costs,
//! and what using it costs afterwards.
//!
//! Run `cargo +stable run --release -p measure` to build it and get the counts. For timings that
//! can be trusted on the machine this was written on, start the built `target\release\measure.exe`
//! itself (`measure::launch` says why). Arguments select results, for example `measure.exe m2 m4 use`.
//!
//! `RESULT` lines (their shapes are shared with the four candidate builds this design came from):
//!
//! - `RESULT m0..m4 allocs bytes ns`: the allocator calls of `cx.create(window)` and the time of
//!   that call plus the drop of the scope. m0: the registry holds only the clock, a mod of another
//!   type. m1: theme. m2: logger without sink. m3: status bar and clock. m4: all four.
//! - `RESULT plain`: the m4 behaviour written by hand, see [`Plain`].
//! - `RESULT size`: `size_of` of `Scope<Window>` and of `Window`.
//! - `RESULT registration`: the allocator calls of registering the four mods and locking.
//! - `RESULT use`: one resize plus one rendering, on [`Plain`] and on an m4 window. The rendering
//!   returns a new `String` in both.
//! - `RESULT emit hooks=N`: one emit of a shared event with N hooks, each of a mod with a child.
//! - `RESULT lookup`: `Scope::child::<Logger>()` on an m4 window.
//!
//! The `Window` with its title is built before counting and timing start; its drop is inside the
//! timed region and frees only. `allocs` counts calls to `alloc` and `realloc`. Timing follows
//! `measure::timing`: 1,048,576 iterations per run, best of 7 runs, every run bracketed by a
//! calibration, taken again while the runs spread more than 10%. `SPREAD` lines report what was
//! reached and say `UNRELIABLE` with the reason where a result should not be trusted. Every
//! timed row is taken in eight placements, which differ in the position of the stack and in the
//! state of the system heap (`measure::timing::Bench::in_placements` says why), and reports the
//! fastest; an `INFO .. placements` line gives the slowest and says `PLACEMENT` where the two
//! are more than 10% apart.
//!
//! `INFO` lines add detail: the size of every allocation of a create in order, the drop on its
//! own, the parts of `use`, and the conditions of the run. On Windows the measurements run in a
//! second process, pinned to one fast core; see `measure::launch`. The timings belong to this
//! executable: the `layouts` binary shows how far they move when the same code is linked at
//! other addresses.
//!
//! The sizes map to their origin as follows (m4, in order): the node of the `Logger` 32 (16 for
//! the link, 16 for the logger); the `clock` string 5 and the status bar's segment list 96, which
//! `Plain` allocates too; the node of the `Clock` 32; the node of the `Scope<StatusBar>` 64.

#![forbid(unsafe_code)]

use std::fmt::Write;
use std::hint::black_box;

use di::{Builder, Cx, Event, EventMut, Registry, Scope};
use editor_core::{Theme, Window, WindowOps};
use measure::alloc::{Counting, count};
use measure::timing::{Bench, MAX_SPREAD, PLACEMENTS, Timing};
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The floor: what the four mods do to a window, written as one struct with direct calls.
struct Plain {
    // Field order gives the scenario's drop order: clock, status bar, logger, window.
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

#[derive(Clone, Copy)]
struct Mods {
    theme: bool,
    logger: bool,
    statusbar: bool,
    clock: bool,
}

fn registry(mods: Mods) -> Registry {
    let mut builder = Builder::new();
    if mods.theme {
        mod_theme::register(&mut builder);
    }
    if mods.logger {
        mod_logger::register(&mut builder, None);
    }
    if mods.statusbar {
        mod_statusbar::register(&mut builder, None);
    }
    if mods.clock {
        mod_clock::register(&mut builder, None);
    }
    builder.build()
}

/// Counts the allocator calls of `create` for a window built beforehand, and times `create` plus
/// the drop of what it returns. Returns the time.
fn create_and_drop<S>(bench: &Bench, name: &str, create: impl Fn(Window) -> S) -> f64 {
    let window = Window::new("main");
    let (scope, created) = count(|| create(window));
    let ((), dropped) = count(|| drop(scope));
    let (timing, slowest) = bench.in_placements(|| bench.time(|| Window::new("main"), &create));
    println!(
        "RESULT {name} allocs={} bytes={} ns={:.1}",
        created.allocs + created.reallocs,
        created.bytes,
        timing.best
    );
    spread(name, timing);
    placements(name, timing, slowest);
    // The drop also frees the title, which was allocated before counting started.
    println!(
        "INFO {name} create: {} alloc of sizes {:?}, {} realloc; drop: {} free, one of them the title",
        created.allocs, created.sizes, created.reallocs, dropped.frees
    );
    // The drop on its own: here the create is part of building the input.
    let dropping = bench.time(|| create(Window::new("main")), drop);
    println!("INFO {name} of that the drop alone: ns={:.1}", dropping.best);
    timing.best
}

fn spread(name: &str, timing: Timing) {
    let verdict = timing.doubt().map(|why| format!(" UNRELIABLE: {why}")).unwrap_or_default();
    println!(
        "SPREAD {name} best={:.2} median={:.2} worst={:.2} median_over_best={:+.1}% attempts={}{verdict}",
        timing.best,
        timing.median,
        timing.worst,
        timing.spread() * 100.0,
        timing.attempts
    );
}

/// Says how far the slowest placement was from the fastest, which is the one reported.
fn placements(name: &str, fastest: Timing, slowest: f64) {
    let moved = (slowest - fastest.best) / fastest.best;
    let verdict =
        if moved > MAX_SPREAD { " PLACEMENT: where the stack and the heap blocks lie moves this result" } else { "" };
    println!(
        "INFO {name} over {PLACEMENTS} placements: fastest {:.2} ns, slowest {:.2} ns ({:+.1}%){verdict}",
        fastest.best,
        slowest,
        moved * 100.0
    );
}

/// A row that is only reported in an `INFO` line: the fastest of the placements.
fn placed(bench: &Bench, measure: impl FnMut() -> Timing) -> Timing {
    bench.in_placements(measure).0
}

/// The size a use workload resizes to; it alternates so that the rendering changes.
#[inline(always)]
fn size_of_round(round: u32) -> (u32, u32) {
    (640 + (round & 1), black_box(480))
}

/// A parent of eight bytes that no mod is registered for.
struct Small(#[allow(dead_code)] u64);

/// A small parent for the emit measurements.
struct Probe {
    seed: u64,
}

/// A shared event whose hooks add to the sum in the arguments.
enum Sum {}

impl Event for Sum {
    type Parent = Probe;
    type Args<'a> = u64;
}

/// The same as an exclusive event.
enum SumMut {}

impl EventMut for SumMut {
    type Parent = Probe;
    type Args<'a> = u64;
}

struct Part<const N: usize>(u64);

/// A registry whose first `hooks` of three mods of `Probe` hook both events with their child,
/// and one that hooks them without a child if `bare` is set.
fn probe_registry(hooks: usize, bare: bool) -> Registry {
    fn part<const N: usize>(builder: &mut Builder, hooked: bool) {
        let attached = builder.attach(|_, probe: &mut Probe| Part::<N>(probe.seed + N as u64));
        if hooked {
            attached
                .on::<Sum>(|_, probe, part, sum| *sum += probe.seed + part.0)
                .on_mut::<SumMut>(|_, probe, part, sum| *sum += probe.seed + part.0);
        }
    }
    let mut builder = Builder::new();
    part::<1>(&mut builder, hooks > 0);
    part::<2>(&mut builder, hooks > 1);
    part::<3>(&mut builder, hooks > 2);
    if bare {
        builder.on::<Sum>(|_, probe, sum| *sum += probe.seed);
        builder.on_mut::<SumMut>(|_, probe, sum| *sum += probe.seed);
    }
    builder.build()
}

fn emits(bench: &Bench) {
    for hooks in [0, 1, 3] {
        let registry = probe_registry(hooks, false);
        let cx = registry.cx();
        let mut probe = cx.create(Probe { seed: 1 });
        let mut sum = 0;
        let (shared, slowest) =
            bench.in_placements(|| bench.time_each(|_| black_box(&probe).emit::<Sum>(black_box(cx), &mut sum)));
        let exclusive =
            placed(bench, || bench.time_each(|_| black_box(&mut probe).emit_mut::<SumMut>(black_box(cx), &mut sum)));
        black_box(sum);
        println!("RESULT emit hooks={hooks} ns={:.2}", shared.best);
        spread(&format!("emit-{hooks}"), shared);
        placements(&format!("emit-{hooks}"), shared, slowest);
        println!("INFO emit_mut hooks={hooks} ns={:.2}", exclusive.best);
        spread(&format!("emit_mut-{hooks}"), exclusive);
    }
    // One hook that has no child: the chain is not touched.
    let registry = probe_registry(0, true);
    let cx = registry.cx();
    let probe = cx.create(Probe { seed: 1 });
    let mut sum = 0;
    let bare = placed(bench, || bench.time_each(|_| black_box(&probe).emit::<Sum>(black_box(cx), &mut sum)));
    black_box(sum);
    println!("INFO emit with one hook that has no child: ns={:.2}", bare.best);
    // The lookup alone: an event without hooks in a registry that knows no event at all.
    let empty = Builder::new().build();
    let cx = empty.cx();
    let probe = cx.create(Probe { seed: 1 });
    let mut sum = 0;
    let none = placed(bench, || bench.time_each(|_| black_box(&probe).emit::<Sum>(black_box(cx), &mut sum)));
    println!("INFO emit through an empty registry: ns={:.2}", none.best);
}

fn main() {
    measure::launch::settle();
    let only: Vec<String> = std::env::args().skip(1).collect();
    let wanted = |name: &str| only.is_empty() || only.iter().any(|wanted| wanted == name);
    let bench = Bench::new();

    let none = Mods { theme: false, logger: false, statusbar: false, clock: false };
    let all = Mods { theme: true, logger: true, statusbar: true, clock: true };
    let variants = [
        ("m0", Mods { clock: true, ..none }),
        ("m1", Mods { theme: true, ..none }),
        ("m2", Mods { logger: true, ..none }),
        ("m3", Mods { statusbar: true, clock: true, ..none }),
        ("m4", all),
    ];
    let mut m4_ns = None;
    for (name, mods) in variants {
        if wanted(name) {
            let registry = registry(mods);
            let cx = registry.cx();
            let ns = create_and_drop(&bench, name, |window| black_box(cx).create(window));
            if name == "m4" {
                m4_ns = Some(ns);
            }
            if name == "m0" || name == "m1" {
                // The same create with the `Window` value assembled right before it, around a
                // title that was allocated outside. How the cost of a type without mods (m0)
                // and of a patch (m1) splits depends on which of the two forms is timed; their
                // sum against the bare window does not.
                let assembled = placed(&bench, || {
                    bench.time(|| "main".to_string(), |title| black_box(cx).create(Window::new(title)))
                });
                println!(
                    "INFO {name} with the window assembled in the timed region around a title allocated before: ns={:.1}",
                    assembled.best
                );
            }
        }
    }
    if wanted("plain") {
        let plain_ns = create_and_drop(&bench, "plain", Plain::new);
        if let Some(m4_ns) = m4_ns {
            println!("INFO m4 takes {:.2} times as long as plain", m4_ns / plain_ns);
        }
        // What every variant includes: a prebuilt window is moved, then dropped.
        let timing = placed(&bench, || bench.time(|| Window::new("main"), |window| window));
        println!("INFO window alone (moved, then dropped): ns={:.1}", timing.best);
        let timing = placed(&bench, || bench.time(|| "main".to_string(), Window::new));
        println!(
            "INFO window alone, assembled in the timed region around a title allocated before: ns={:.1}",
            timing.best
        );
        let empty = Builder::new().build();
        let cx = empty.cx();
        let timing = placed(&bench, || bench.time(|| Window::new("main"), |window| black_box(cx).create(window)));
        println!("INFO create+drop with an empty registry: ns={:.1}", timing.best);
        // A parent of eight bytes, in a registry that holds all four mods: the lookup that
        // misses without a 48-byte value to move.
        let full = registry(all);
        let cx = full.cx();
        let small = placed(&bench, || bench.time(|| black_box(7u64), |value| black_box(cx).create(Small(value))));
        let bare = placed(&bench, || bench.time(|| black_box(7u64), Small));
        println!(
            "INFO a parent of 8 bytes without mods: create+drop ns={:.2}, the bare value ns={:.2} ({:+.2} ns)",
            small.best,
            bare.best,
            small.best - bare.best
        );
    }

    if wanted("size") {
        println!("RESULT size handle_bytes={} window_bytes={}", size_of::<Scope<Window>>(), size_of::<Window>());
        println!(
            "INFO size plain_bytes={} logger_bytes={} statusbar_scope_bytes={} clock_bytes={} registry_bytes={} cx_bytes={}",
            size_of::<Plain>(),
            size_of::<Logger>(),
            size_of::<Scope<StatusBar>>(),
            size_of::<Clock>(),
            size_of::<Registry>(),
            size_of::<Cx<'_>>(),
        );
    }

    if wanted("registration") {
        let (_, registration) = count(|| registry(all));
        println!(
            "RESULT registration allocs={} bytes={}",
            registration.allocs + registration.reallocs,
            registration.bytes
        );
        println!(
            "INFO registration: {} alloc of sizes {:?}, {} realloc, {} free (the builder's table of attached \
             types, dropped by build)",
            registration.allocs, registration.sizes, registration.reallocs, registration.frees
        );
    }

    if wanted("use") {
        let registry = registry(all);
        let cx = registry.cx();
        let mut plain = Plain::new(Window::new("main"));
        let mut window = cx.create(Window::new("main"));

        // Both sides do the same work: the scenario's steps render the same text. Checked before
        // the timed loops, which do not run the same number of iterations on both sides when a
        // run is taken again.
        plain.resize(1024, 768);
        plain.resize(640, 480);
        window.resize(cx, 1024, 768);
        window.resize(cx, 640, 480);
        let (plain_text, di_text) = (plain.render(), window.render(cx));
        println!("INFO use renders: plain `{plain_text}`, di `{di_text}`");
        if plain_text != di_text {
            println!("INFO use MISMATCH: the two renderings differ");
            std::process::exit(1);
        }

        let (plain_use, plain_slowest) = bench.in_placements(|| {
            bench.time_each(|round| {
                let (width, height) = size_of_round(round);
                plain.resize(width, height);
                black_box(plain.render());
            })
        });
        let (di_use, di_slowest) = bench.in_placements(|| {
            bench.time_each(|round| {
                let (width, height) = size_of_round(round);
                window.resize(cx, width, height);
                black_box(window.render(cx));
            })
        });
        println!("RESULT use plain_ns={:.1} di_ns={:.1}", plain_use.best, di_use.best);
        spread("use-plain", plain_use);
        placements("use-plain", plain_use, plain_slowest);
        spread("use-di", di_use);
        placements("use-di", di_use, di_slowest);
        println!("INFO use: di takes {:+.1} ns", di_use.best - plain_use.best);

        // The same with the rendering written into a buffer that is reused, so that no
        // allocation is part of either side.
        let mut buffer = String::with_capacity(128);
        let plain_buffered = placed(&bench, || {
            bench.time_each(|round| {
                let (width, height) = size_of_round(round);
                plain.resize(width, height);
                buffer.clear();
                plain.render_into(&mut buffer);
                black_box(buffer.len());
            })
        });
        let di_buffered = placed(&bench, || {
            bench.time_each(|round| {
                let (width, height) = size_of_round(round);
                window.resize(cx, width, height);
                buffer.clear();
                window.render_into(cx, &mut buffer);
                black_box(buffer.len());
            })
        });
        println!(
            "INFO use into a reused buffer: plain_ns={:.1} di_ns={:.1} ({:+.1} ns)",
            plain_buffered.best,
            di_buffered.best,
            di_buffered.best - plain_buffered.best
        );
        spread("use-buffered-plain", plain_buffered);
        spread("use-buffered-di", di_buffered);

        // The two halves on their own.
        let plain_resize = placed(&bench, || {
            bench.time_each(|round| {
                let (width, height) = size_of_round(round);
                black_box(&mut plain).resize(width, height);
            })
        });
        let di_resize = placed(&bench, || {
            bench.time_each(|round| {
                let (width, height) = size_of_round(round);
                black_box(&mut window).resize(cx, width, height);
            })
        });
        println!(
            "INFO resize alone: plain_ns={:.2} di_ns={:.2} ({:+.2} ns)",
            plain_resize.best,
            di_resize.best,
            di_resize.best - plain_resize.best
        );
        let plain_render = placed(&bench, || {
            bench.time_each(|_| {
                buffer.clear();
                black_box(&plain).render_into(&mut buffer);
                black_box(buffer.len());
            })
        });
        let di_render = placed(&bench, || {
            bench.time_each(|_| {
                buffer.clear();
                black_box(&window).render_into(cx, &mut buffer);
                black_box(buffer.len());
            })
        });
        println!(
            "INFO render alone, into a reused buffer: plain_ns={:.1} di_ns={:.1} ({:+.1} ns)",
            plain_render.best,
            di_render.best,
            di_render.best - plain_render.best
        );
    }

    if wanted("emit") {
        emits(&bench);
    }

    if wanted("lookup") {
        let registry = registry(all);
        let cx = registry.cx();
        let window = cx.create(Window::new("main"));
        let (first, slowest) = bench.in_placements(|| {
            bench.time_each(|_| {
                black_box(black_box(&window).child::<Logger>().map(|logger| logger.resizes));
            })
        });
        println!("RESULT lookup ns={:.2}", first.best);
        spread("lookup", first);
        placements("lookup", first, slowest);
        let second = placed(&bench, || {
            bench.time_each(|_| {
                black_box(black_box(&window).child::<Scope<StatusBar>>().map(|bar| bar.segments.len()));
            })
        });
        let missing = placed(&bench, || {
            bench.time_each(|_| {
                black_box(black_box(&window).child::<Clock>().map(|clock| clock.ticks));
            })
        });
        println!(
            "INFO lookup: the first of two children {:.2} ns, the second {:.2} ns, a type that is not there {:.2} ns",
            first.best, second.best, missing.best
        );
    }
    println!("INFO {}", bench.summary());
    println!(
        "INFO the timings are one draw: other executables of the same source, and now and then another process of \
         the same executable, were 10 to 17% slower in single rows (the `layouts` binary takes several draws)"
    );
}
