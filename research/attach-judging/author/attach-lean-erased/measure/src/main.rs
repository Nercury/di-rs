//! Measures the editor scenario: what creating one window with its mods and dropping it costs.
//! Run: `cargo +stable run --release -p measure`, or, for timings that can be trusted on the
//! machine this was written on, the built `target\release\measure.exe` itself (`measure::launch`
//! says why). Arguments select variants, for example `measure.exe m2 m4`.
//!
//! `RESULT` lines (their shapes are shared by all candidate builds):
//!
//! - `RESULT m0..m4 allocs bytes ns`: the allocator calls of `registry.create(window)` and the
//!   time of that call plus the drop of the scope. m0: the registry holds only the clock, a mod of
//!   another type. m1: theme. m2: logger without sink. m3: status bar and clock. m4: all four.
//! - `RESULT plain`: the m4 behaviour written by hand, see [`Plain`].
//! - `RESULT size`: `size_of` of `Scope<Window>` and of `Window`.
//! - `RESULT registration`: the allocator calls of building the m4 registry.
//! - `RESULT use`: one resize plus one rendering into a reused buffer, on [`Plain`] and on an m4
//!   window.
//!
//! The `Window` with its title is built before counting and timing start; its drop is inside the
//! timed region and frees only. `allocs` counts calls to `alloc` and `realloc`. Timing follows
//! `measure::timing`: 1,048,576 iterations per run, best of 7 runs, taken again while the runs
//! spread more than 10%; `SPREAD` lines report what was reached. `INFO` lines add detail: the size
//! of every allocation of a create in order, what a bare window costs in the same loop, and the
//! conditions of the run. On Windows the measurements run in a second process, pinned to the fast
//! cores; see `measure::launch`.
//!
//! The sizes map to their origin as follows (m4, in order): the logger's `Rc<Cell<u32>>` 24, the
//! boxed resize hook 8, the window's resize hook list 64, the boxed render hook 8, the render hook
//! list 64, di's node for the `Logger` 32; the `clock` string 5, the status bar's segment list 96,
//! di's node for the `Clock` 32, the `Rc<Scope<StatusBar>>` 64, the boxed render hook with its
//! `Weak` 8, di's node for that `Rc` 24.

#![forbid(unsafe_code)]

use std::fmt::Write;
use std::hint::black_box;

use core::{Theme, Window};
use di::{Builder, Registry, Scope};
use measure::alloc::{Counting, count};
use measure::timing::{Bench, Timing};
use mod_clock::Clock;
use mod_statusbar::StatusBar;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The floor: what the four mods do to a window, written as one struct with direct calls.
struct Plain {
    // Field order gives the scenario's drop order: clock, status bar, window.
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
/// the drop of what it returns.
fn create_and_drop<S>(bench: &Bench, name: &str, create: impl Fn(Window) -> S) {
    let window = Window::new("main");
    let (scope, created) = count(|| create(window));
    let ((), dropped) = count(|| drop(scope));
    let timing = bench.time(|| Window::new("main"), &create);
    println!(
        "RESULT {name} allocs={} bytes={} ns={:.1}",
        created.allocs + created.reallocs,
        created.bytes,
        timing.best
    );
    spread(name, timing);
    // The drop also frees the title, which was allocated before counting started.
    println!(
        "INFO {name} create: {} alloc of sizes {:?}, {} realloc; drop: {} free, one of them the title",
        created.allocs, created.sizes, created.reallocs, dropped.frees
    );
}

fn spread(name: &str, timing: Timing) {
    let verdict = timing.doubt().map(|why| format!(" UNRELIABLE: {why}")).unwrap_or_default();
    println!(
        "SPREAD {name} best={:.1} median={:.1} worst={:.1} spread={:.1}% attempts={}{verdict}",
        timing.best,
        timing.median,
        timing.worst,
        timing.spread() * 100.0,
        timing.attempts
    );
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
    for (name, mods) in variants {
        if wanted(name) {
            let registry = registry(mods);
            create_and_drop(&bench, name, |window| registry.create(window));
        }
    }
    if wanted("plain") {
        create_and_drop(&bench, "plain", Plain::new);
        // What every variant includes: a prebuilt window is moved, then dropped.
        let timing = bench.time(|| Window::new("main"), |window| window);
        println!("INFO window alone (moved, then dropped): ns={:.1}", timing.best);
        let empty = Builder::new().build();
        let timing = bench.time(|| Window::new("main"), |window| empty.create(window));
        println!("INFO create+drop with an empty registry: ns={:.1}", timing.best);
    }

    if wanted("size") {
        println!("RESULT size handle_bytes={} window_bytes={}", size_of::<Scope<Window>>(), size_of::<Window>());
    }

    if wanted("registration") {
        let (_, registration) = count(|| registry(all));
        println!(
            "RESULT registration allocs={} bytes={}",
            registration.allocs + registration.reallocs,
            registration.bytes
        );
        println!(
            "INFO registration: {} alloc of sizes {:?}, {} realloc, {} free (the builder's duplicate check: its table grew once, and is dropped by build)",
            registration.allocs, registration.sizes, registration.reallocs, registration.frees
        );
    }

    if wanted("use") {
        // One resize and one rendering, alternating between two sizes.
        let sizes = {
            let mut flip = false;
            move || {
                flip = !flip;
                if flip { (1024, 768) } else { (640, 480) }
            }
        };
        let mut buffer = String::with_capacity(128);
        let mut plain = Plain::new(Window::new("main"));
        let plain_use = bench.time(sizes, |(width, height)| {
            plain.resize(width, height);
            buffer.clear();
            plain.render_into(&mut buffer);
            black_box(buffer.len())
        });
        let plain_text = buffer.clone();
        let registry = registry(all);
        let mut window = registry.create(Window::new("main"));
        let di_use = bench.time(sizes, |(width, height)| {
            window.resize(width, height);
            buffer.clear();
            window.render_into(&mut buffer);
            black_box(buffer.len())
        });
        println!("RESULT use plain_ns={:.1} di_ns={:.1}", plain_use.best, di_use.best);
        spread("use-plain", plain_use);
        spread("use-di", di_use);
        println!("INFO use renders: plain `{plain_text}`, di `{buffer}`");
    }
    println!("INFO {}", bench.summary());
}
