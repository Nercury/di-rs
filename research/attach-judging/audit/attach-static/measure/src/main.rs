//! Measurement harness for the static design. Run: `cargo +stable run --release -p measure`.
//!
//! Variants, all without sink or drop recorder:
//! - `m0`: `Window` is declared and has no mods; the registry holds a mod of another parent type.
//! - `m1`: theme only. `m2`: logger only. `m3`: status bar + clock. `m4`: all four.
//! - `plain`: the `m4` behaviour written by hand without `di` ([`plain::All`]): one struct that
//!   owns the window, the logger state, the status bar and the clock, with direct calls.
//!
//! **Counts.** Allocations and bytes are counted around `core::open(&registry, window)` plus the
//! drop of the result. The `Window`, with its title `String`, is built before the counted region.
//!
//! **Time.** One operation is `core::open_window(&registry, "")` plus the drop of the result, in a
//! function that is not inlined ([`open_and_drop`]). The title is empty so that the window's own
//! `String` neither allocates nor frees inside the timed region; no baseline is subtracted. The
//! last `INFO` lines give the same operation with the title "main" and the cost of the title.
//!
//! Every `m` variant is timed together with the same behaviour written by hand (`plain::*`), run
//! by run in alternation, so that both see the same machine load. A run is `iterations` calls; a
//! result is the fastest of `RUNS` runs. If the slowest run of either side is more than
//! `MAX_SPREAD` above its fastest, the pair is measured again, up to `ATTEMPTS` times, and the
//! attempt with the smallest spread is reported, with its spread, on the `INFO` line.

// The counting allocator, and with it all `unsafe`, is in this package's library.
#![forbid(unsafe_code)]

use std::hint::black_box;
use std::time::Instant;

use core::{OpenWindow, Window, WindowMod};
use di::{Create, Registry};
use measure::count;
use mod_statusbar::StatusBar;

const RUNS: usize = 7;
const ATTEMPTS: usize = 12;
const MAX_SPREAD: f64 = 0.10;

/// The behaviour of each variant written by hand: the floor the static design is compared with.
// Most fields are never read: they are held for what creating and dropping them costs.
#[allow(dead_code)]
mod plain {
    use std::fmt::Write;

    use core::{Sink, Theme, Window};
    use mod_clock::Clock;
    use mod_logger::ResizeLog;
    use mod_statusbar::StatusBar;

    /// What the registrations carry in the registry: the optional sink of the logger and the
    /// optional drop recorders of the status bar and the clock. All `None` in the measurements,
    /// but read at run time, as the mods read theirs.
    #[derive(Default)]
    pub struct Config {
        pub logger_sink: Option<Sink>,
        pub status_bar_log: Option<Sink>,
        pub clock_log: Option<Sink>,
    }

    /// `m0`: the window alone.
    pub struct Bare {
        pub window: Window,
    }

    /// `m1`: the theme patch.
    pub struct Themed {
        pub window: Window,
    }

    /// `m2`: the logger's state.
    pub struct Logged {
        pub log: ResizeLog,
        pub window: Window,
    }

    /// `m3`: the status bar and its clock.
    pub struct WithBar {
        // Field order is the drop order: clock, status bar, window.
        pub clock: Clock,
        pub status_bar: StatusBar,
        pub window: Window,
    }

    /// `m4`, the `plain` variant: everything the four mods do.
    pub struct All {
        // Field order is the drop order: clock, status bar, logger, window.
        pub clock: Clock,
        pub status_bar: StatusBar,
        pub log: ResizeLog,
        pub window: Window,
    }

    pub fn bare(_config: &Config, window: Window) -> Bare {
        Bare { window }
    }

    pub fn themed(_config: &Config, mut window: Window) -> Themed {
        window.theme = Theme::Dark;
        Themed { window }
    }

    pub fn logged(config: &Config, window: Window) -> Logged {
        Logged { log: ResizeLog::new(config.logger_sink.clone()), window }
    }

    fn bar_with_clock(config: &Config) -> (StatusBar, Clock) {
        let mut status_bar = StatusBar::new(config.status_bar_log.clone());
        status_bar.segments.push("clock".to_string());
        (status_bar, Clock::new(config.clock_log.clone()))
    }

    pub fn with_bar(config: &Config, window: Window) -> WithBar {
        let (status_bar, clock) = bar_with_clock(config);
        WithBar { clock, status_bar, window }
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
}

/// The timed operation of the `m` variants.
#[inline(never)]
fn open_and_drop<C, I>(registry: &C, title: &str)
where
    C: Create<Window, I>,
    C::Children: WindowMod,
{
    drop(black_box(core::open_window(registry, title)));
}

/// The timed operation of the hand-written floors. `build` is a function item, so the call is as
/// static as the ones in [`open_and_drop`].
#[inline(never)]
fn build_and_drop<T>(build: impl Fn(&plain::Config, Window) -> T, config: &plain::Config, title: &str) {
    drop(black_box(build(config, Window::new(title))));
}

struct Timing {
    /// Fastest run, ns per iteration.
    best: f64,
    /// (slowest - fastest) / fastest over the runs of the reported attempt.
    spread: f64,
}

fn run(iterations: u64, op: &mut impl FnMut()) -> f64 {
    let start = Instant::now();
    for _ in 0..iterations {
        op();
    }
    start.elapsed().as_nanos() as f64 / iterations as f64
}

/// Times two operations in alternating runs. Returns their timings and the attempt reported.
fn time_pair(iterations: u64, mut a: impl FnMut(), mut b: impl FnMut()) -> (Timing, Timing, usize) {
    let mut reported: Option<(Timing, Timing, usize)> = None;
    for attempt in 1..=ATTEMPTS {
        let (mut runs_a, mut runs_b) = ([0f64; RUNS], [0f64; RUNS]);
        for index in 0..RUNS {
            runs_a[index] = run(iterations, &mut a);
            runs_b[index] = run(iterations, &mut b);
        }
        let timing = |runs: [f64; RUNS]| {
            let best = runs.iter().copied().fold(f64::MAX, f64::min);
            let worst = runs.iter().copied().fold(0.0, f64::max);
            Timing { best, spread: (worst - best) / best }
        };
        let (a, b) = (timing(runs_a), timing(runs_b));
        let spread = a.spread.max(b.spread);
        if reported.as_ref().is_none_or(|(kept_a, kept_b, _)| spread < kept_a.spread.max(kept_b.spread)) {
            reported = Some((a, b, attempt));
        }
        if spread <= MAX_SPREAD {
            break;
        }
    }
    reported.expect("at least one attempt")
}

/// Measures one variant and its hand-written floor. Prints `RESULT <name>` and an `INFO` line;
/// returns the floor's line fields (allocations, bytes, ns) for the `plain` result.
macro_rules! variant {
    ($name:literal, $iterations:expr, $registry:expr, $floor:path) => {{
        let registry = $registry;

        let window = Window::new("main");
        let (scope, created) = count(|| core::open(&registry, window));
        let ((), dropped) = count(|| drop(scope));
        let (allocs, bytes) = (created.allocs + dropped.allocs, created.bytes + dropped.bytes);

        let config = plain::Config::default();
        let window = Window::new("main");
        let (built, created) = count(|| $floor(&config, window));
        let ((), dropped) = count(|| drop(built));
        let (floor_allocs, floor_bytes) = (created.allocs + dropped.allocs, created.bytes + dropped.bytes);

        let (timing, floor, attempt) = time_pair(
            $iterations,
            || open_and_drop(black_box(&registry), black_box("")),
            || build_and_drop($floor, black_box(&config), black_box("")),
        );
        println!("RESULT {} allocs={allocs} bytes={bytes} ns={:.2}", $name, timing.best);
        println!(
            "INFO {} iterations={} spread={:.1}% attempt={attempt} | by hand: allocs={floor_allocs} bytes={floor_bytes} ns={:.2} spread={:.1}%",
            $name,
            $iterations,
            timing.spread * 100.0,
            floor.best,
            floor.spread * 100.0
        );
        (floor_allocs, floor_bytes, floor)
    }};
}

fn main() {
    const FAST: u64 = 20_000_000;
    const SLOW: u64 = 2_000_000;

    println!(
        "INFO method runs={RUNS} max_spread={:.0}% attempts<={ATTEMPTS}; ns = fastest run, per create+drop",
        MAX_SPREAD * 100.0
    );

    variant!(
        "m0",
        FAST,
        Registry::new().with(core::register()).with(di::parent::<StatusBar>()).with(mod_clock::register(None)),
        plain::bare
    );
    variant!("m1", FAST, Registry::new().with(core::register()).with(mod_theme::register()), plain::themed);
    variant!("m2", FAST, Registry::new().with(core::register()).with(mod_logger::register(None)), plain::logged);
    variant!(
        "m3",
        SLOW,
        Registry::new().with(core::register()).with(mod_statusbar::register(None)).with(mod_clock::register(None)),
        plain::with_bar
    );

    let all_four = || {
        Registry::new()
            .with(core::register())
            .with(mod_theme::register())
            .with(mod_logger::register(None))
            .with(mod_statusbar::register(None))
            .with(mod_clock::register(None))
    };
    let (plain_allocs, plain_bytes, plain_timing) = variant!("m4", SLOW, all_four(), plain::all);
    println!("RESULT plain allocs={plain_allocs} bytes={plain_bytes} ns={:.2}", plain_timing.best);

    let (registry, registration) = count(all_four);
    let window = core::open_window(&registry, "main");
    println!("RESULT size handle_bytes={} window_bytes={}", size_of_val(&window), size_of::<Window>());
    println!(
        "INFO size registry_bytes={} plain_bytes={} children_bytes={}",
        size_of_val(&registry),
        size_of::<plain::All>(),
        size_of_val(window.parts().1)
    );
    drop(window);
    println!("RESULT registration allocs={} bytes={}", registration.allocs, registration.bytes);

    // One resize and one render of a window with all four mods, against the hand-written struct.
    {
        let mut by_hand = plain::all(&plain::Config::default(), Window::new("main"));
        let mut window = core::open_window(&registry, "main");
        let (by_hand_timing, di_timing, attempt) = time_pair(
            SLOW,
            || {
                by_hand.resize(black_box(1024), black_box(768));
                black_box(by_hand.render());
            },
            || {
                window.resize(black_box(1024), black_box(768));
                black_box(window.render());
            },
        );
        println!("RESULT use plain_ns={:.2} di_ns={:.2}", by_hand_timing.best, di_timing.best);
        println!(
            "INFO use iterations={SLOW} spread: plain {:.1}% di {:.1}% attempt={attempt}; one render allocates its String",
            by_hand_timing.spread * 100.0,
            di_timing.spread * 100.0
        );
    }

    // The same operation with a title that allocates, and the title's own cost, for comparison
    // with harnesses that build the window inside the timed region.
    {
        let config = plain::Config::default();
        let (with_title, title, attempt) = time_pair(
            SLOW,
            || open_and_drop(black_box(&registry), black_box("main")),
            || build_and_drop(plain::bare, black_box(&config), black_box("main")),
        );
        println!(
            "INFO title m4 with title \"main\" ns={:.2} (spread {:.1}%); Window::new(\"main\") + drop alone ns={:.2} (spread {:.1}%); attempt={attempt}",
            with_title.best,
            with_title.spread * 100.0,
            title.best,
            title.spread * 100.0
        );
    }
}
