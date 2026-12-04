//! Measurements of the `attach-components` build.
//!
//! Run: `cargo +stable run --release -p measure`.
//!
//! Create and drop: one window is created with its mods and its components are dropped again
//! (`Scope::into_parent`). The `Window` value, with its title `String`, is built once outside the
//! counted and timed region and recycled from one iteration to the next, so it never shows up in
//! the numbers. The hand-written floor (`plain`) is measured the same way.
//!
//! Allocations are counted around one create and one drop per variant. The timed loops run with
//! the counters switched off (see the `measure` library). `--count-while-timing` leaves them on,
//! to show what they would add to the timings.
//!
//! The process keeps some small allocations alive for the whole run (the ballast in `main`), so
//! that the timings do not depend on the state the Windows heap happens to be in.
//!
//! Timing: cases that are compared with each other are timed as one group. A set is 7 runs of
//! every case in turn, 1,000,000 iterations each, and a case reports its fastest run. The spread
//! of a case is (slowest - fastest) / fastest over the set, and the spread of a set is that of its
//! worst case. A group runs at least 3 sets, and more while none is within 10%, up to 8. The
//! fastest set within 10% is reported. The machine has cores of two speeds and slows down as a
//! whole when other builds run, and a set timed in such a phase is steady but slow, so a low
//! spread alone does not pick the right set.
//!
//! `RESULT` lines have the shapes shared by all candidate builds. `INFO` lines add detail.
//! `VARIANT` lines report two alternatives to what `mod-logger` does: the library variant in
//! `resolved`, whose hook lists are resolved in advance, and a hook that looks its component up
//! by type on every call instead of getting it by the slot fixed at registration.

#![forbid(unsafe_code)]

mod plain;
mod resolved;

use std::fmt::Write;
use std::hint::black_box;
use std::time::Instant;

use di::{Registry, Scope};
use editor_core::{Render, Resized, Window, WindowOps};
use measure::{Counts, counted};

use plain::Plain;

const ITERATIONS: u32 = 1_000_000;
const RUNS: usize = 7;
const MAX_SPREAD: f64 = 0.10;
const MIN_SETS: usize = 3;
const MAX_SETS: usize = 8;

#[derive(Clone, Copy)]
struct Timing {
    /// Fastest run of the reported set, in ns per iteration.
    best: f64,
    /// (slowest - fastest) / fastest over the reported set.
    spread: f64,
}

/// One set: `RUNS` runs of every case in turn.
struct Set {
    timings: Vec<Timing>,
    /// The largest spread among the cases.
    spread: f64,
    /// Sum of the cases' fastest runs, to compare sets of one group by speed.
    total: f64,
}

/// Times the cases of one group. Each case runs `ITERATIONS` iterations per call.
fn time(group: &str, cases: &mut [&mut dyn FnMut()]) -> Vec<Timing> {
    let mut sets: Vec<Set> = Vec::new();
    while sets.len() < MAX_SETS && (sets.len() < MIN_SETS || sets.iter().all(|set| set.spread > MAX_SPREAD)) {
        let mut fastest = vec![f64::INFINITY; cases.len()];
        let mut slowest = vec![0f64; cases.len()];
        for _ in 0..RUNS {
            for (index, case) in cases.iter_mut().enumerate() {
                let start = Instant::now();
                case();
                let ns = start.elapsed().as_nanos() as f64 / f64::from(ITERATIONS);
                fastest[index] = fastest[index].min(ns);
                slowest[index] = slowest[index].max(ns);
            }
        }
        let timings: Vec<Timing> =
            fastest.iter().zip(&slowest).map(|(&best, &slow)| Timing { best, spread: (slow - best) / best }).collect();
        let spread = timings.iter().map(|timing| timing.spread).fold(0f64, f64::max);
        sets.push(Set { timings, spread, total: fastest.iter().sum() });
    }

    let ran = sets.len();
    let steady = sets.iter().filter(|set| set.spread <= MAX_SPREAD).count();
    // The fastest set within the limit, or else the steadiest one.
    let reported = if steady > 0 {
        sets.into_iter().filter(|set| set.spread <= MAX_SPREAD).min_by(|a, b| a.total.total_cmp(&b.total))
    } else {
        sets.into_iter().min_by(|a, b| a.spread.total_cmp(&b.spread))
    };
    let reported = reported.expect("at least one set ran");
    let verdict = if steady > 0 { "within 10%" } else { "ABOVE 10% in every set" };
    println!(
        "INFO timing {group}: worst spread {:.1}% ({verdict}); {ran} sets ran, {steady} within 10%",
        reported.spread * 100.0
    );
    reported.timings
}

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

/// The four mods, except that the logger's hooks have no component of their own and find the
/// logger by type on every call. In `mod-logger` they get it by the slot fixed at registration.
fn registry_with_logger_by_type() -> Registry {
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    registry.attach(|_, _: &mut Window| mod_logger::Logger::new(None));
    registry.on(|_: &mut Window, components, _: &mut Resized| {
        if let Some(logger) = components.get_mut::<mod_logger::Logger>() {
            logger.resizes += 1;
        }
    });
    registry.on(|_: &mut Window, components, render: &mut Render| {
        if let Some(logger) = components.get::<mod_logger::Logger>() {
            let _ = write!(render.out, " resizes={}", logger.resizes);
        }
    });
    mod_statusbar::register(&mut registry, None);
    mod_clock::register(&mut registry, None);
    registry
}

/// One create-and-drop case: its registry and the window it recycles.
struct Case {
    name: &'static str,
    registry: Registry,
    window: Option<Window>,
    created: Counts,
    components: usize,
    balanced: bool,
}

impl Case {
    /// Counts the allocations of one create and checks that dropping the components frees them.
    fn new(name: &'static str, registry: Registry) -> Case {
        let window = Window::new("main");
        let (scope, created) = counted(|| registry.create(window));
        let components = scope.component_count();
        let (window, dropped) = counted(|| scope.into_parent());
        let balanced = created.allocs == created.frees + dropped.frees && dropped.allocs == 0;
        Case { name, registry, window: Some(window), created, components, balanced }
    }

    fn run(&mut self) {
        let mut window = self.window.take().expect("the window is put back after every run");
        for _ in 0..ITERATIONS {
            black_box(&mut window);
            let scope = black_box(&self.registry).create(window);
            black_box(&scope);
            window = scope.into_parent();
        }
        self.window = Some(window);
    }
}

fn main() {
    let mut consistent = true;

    // Ballast: a few thousand small allocations (8 to 128 bytes) made first and kept for the whole
    // run. Without them the Windows heap was, by the time the use groups run, in a state where
    // allocating and freeing one 64-byte block took 165 to 270 ns instead of 20 (measured with a
    // bare `Vec::with_capacity(64)`), which made a render of either kind take about 320 ns instead
    // of about 65. Eight live blocks per size were enough to avoid it. What the heap does
    // differently in that state was not identified.
    let ballast: Vec<Vec<u8>> = (0..4096).map(|index| Vec::with_capacity(8 + 8 * (index % 16))).collect();
    black_box(&ballast);
    if std::env::args().any(|argument| argument == "--count-while-timing") {
        measure::count_always();
        println!("INFO the allocation counters stay on while timing");
    }

    // m0 holds a registration for another parent type, so the lookup for `Window` hashes and
    // misses. `m0-empty` is a registry with no registration at all.
    let mut cases = [
        Case::new("m0", registry(false, false, false, true)),
        Case::new("m1", registry(true, false, false, false)),
        Case::new("m2", registry(false, true, false, false)),
        Case::new("m3", registry(false, false, true, true)),
        Case::new("m4", registry(true, true, true, true)),
        Case::new("m0-empty", Registry::new()),
    ];

    let plain_window = Window::new("main");
    let (plain, plain_created) = counted(|| Plain::new(plain_window));
    let mut plain_recycled = Some(plain.into_window());
    let mut plain_case = || {
        let mut window = plain_recycled.take().expect("the window is put back after every run");
        for _ in 0..ITERATIONS {
            black_box(&mut window);
            let plain = Plain::new(window);
            black_box(&plain);
            window = plain.into_window();
        }
        plain_recycled = Some(window);
    };

    // The no-mod path with a parent of 8 bytes, to tell the lookup from moving a 48-byte window
    // into a scope and back out.
    struct Small(u64);
    let others = registry(false, false, false, true);
    let mut small_case = || {
        for index in 0..ITERATIONS {
            let scope = black_box(&others).create(Small(black_box(u64::from(index))));
            black_box(&scope);
            black_box(scope.into_parent().0);
        }
    };

    let timings = {
        let [m0, m1, m2, m3, m4, empty] = &mut cases;
        time(
            "create+drop",
            &mut [
                &mut || m0.run(),
                &mut || m1.run(),
                &mut || m2.run(),
                &mut || m3.run(),
                &mut || m4.run(),
                &mut || empty.run(),
                &mut plain_case,
                &mut small_case,
            ],
        )
    };
    for (case, timing) in cases.iter().zip(&timings) {
        consistent &= case.balanced;
        // `m0-empty` is not one of the shared variants, so it is not a `RESULT`.
        let kind = if case.name == "m0-empty" { "INFO" } else { "RESULT" };
        println!(
            "{kind} {} allocs={} bytes={} ns={:.1}",
            case.name, case.created.allocs, case.created.bytes, timing.best
        );
        println!(
            "INFO {} components={} drop_frees_all={} spread={:.1}%",
            case.name,
            case.components,
            case.balanced,
            timing.spread * 100.0
        );
    }
    let plain_timing = timings[cases.len()];
    println!("RESULT plain allocs={} bytes={} ns={:.1}", plain_created.allocs, plain_created.bytes, plain_timing.best);
    println!("INFO plain spread={:.1}%", plain_timing.spread * 100.0);
    let small_timing = timings[cases.len() + 1];
    println!(
        "INFO m0-small-parent ns={:.1} (an 8-byte parent without mods; spread {:.1}%)",
        small_timing.best,
        small_timing.spread * 100.0
    );

    println!("RESULT size handle_bytes={} window_bytes={}", size_of::<Scope<Window>>(), size_of::<Window>());
    println!(
        "INFO size plain_bytes={} registry_bytes={} scope_of_unit_bytes={} logger_bytes={} statusbar_scope_bytes={} clock_bytes={}",
        size_of::<Plain>(),
        size_of::<Registry>(),
        size_of::<Scope<()>>(),
        size_of::<mod_logger::Logger>(),
        size_of::<Scope<mod_statusbar::StatusBar>>(),
        size_of::<mod_clock::Clock>(),
    );

    let (all, registration) = counted(|| registry(true, true, true, true));
    println!("RESULT registration allocs={} bytes={}", registration.allocs, registration.bytes);

    // Use: one resize and one render on a window with all four mods, against the same calls on
    // the hand-written struct and on the variant with hook lists resolved in advance. All three
    // renders build the same `String`.
    let mut scope = all.create(Window::new("main"));
    let mut accessed = all.create(Window::new("main"));
    let by_type_registry = registry_with_logger_by_type();
    let mut by_type = by_type_registry.create(Window::new("main"));
    let mut plain = Plain::new(Window::new("main"));
    let resolved_registry = resolved::all_mods();
    let mut resolved = resolved_registry.create(Window::new("main"));
    scope.resize(1024, 768);
    by_type.resize(1024, 768);
    plain.resize(1024, 768);
    resolved::resize(&mut resolved, 1024, 768);
    let (di_text, plain_text, resolved_text) = (scope.render(), plain.render(), resolved::render(&mut resolved));
    if di_text != plain_text || resolved_text != plain_text || by_type.render() != plain_text {
        consistent = false;
        println!("INFO use MISMATCH di={di_text:?} plain={plain_text:?} resolved={resolved_text:?}");
    }
    println!("INFO use render={di_text:?}");

    let both = time(
        "use (resize + render)",
        &mut [
            &mut || {
                for _ in 0..ITERATIONS {
                    plain.resize(black_box(1024), black_box(768));
                    black_box(plain.render());
                }
            },
            &mut || {
                for _ in 0..ITERATIONS {
                    scope.resize(black_box(1024), black_box(768));
                    black_box(scope.render());
                }
            },
            &mut || {
                for _ in 0..ITERATIONS {
                    resolved::resize(&mut resolved, black_box(1024), black_box(768));
                    black_box(resolved::render(&mut resolved));
                }
            },
        ],
    );
    println!("RESULT use plain_ns={:.1} di_ns={:.1}", both[0].best, both[1].best);
    println!("INFO use spread plain={:.1}% di={:.1}%", both[0].spread * 100.0, both[1].spread * 100.0);

    // The two halves of `use`, to separate dispatch from building the `String`, and reaching a
    // component by type from outside a hook.
    let resize = time(
        "resize only",
        &mut [
            &mut || {
                for _ in 0..ITERATIONS {
                    black_box(&mut plain).resize(black_box(1024), black_box(768));
                }
            },
            &mut || {
                for _ in 0..ITERATIONS {
                    black_box(&mut scope).resize(black_box(1024), black_box(768));
                }
            },
            &mut || {
                for _ in 0..ITERATIONS {
                    resolved::resize(black_box(&mut resolved), black_box(1024), black_box(768));
                }
            },
            &mut || {
                for _ in 0..ITERATIONS {
                    let (window, mut components) = black_box(&mut accessed).parts();
                    if let Some(logger) = components.get_mut::<mod_logger::Logger>() {
                        window.size = (black_box(1024), black_box(768));
                        logger.resizes += 1;
                    }
                }
            },
            &mut || {
                for _ in 0..ITERATIONS {
                    black_box(&mut by_type).resize(black_box(1024), black_box(768));
                }
            },
        ],
    );
    println!(
        "VARIANT component-by-type-in-hook resize_ns={:.2} (the logger's hook looks its component up on every call; spread {:.1}%)",
        resize[4].best,
        resize[4].spread * 100.0
    );
    println!(
        "INFO resize-only plain_ns={:.2} di_ns={:.2} (spread plain={:.1}% di={:.1}%)",
        resize[0].best,
        resize[1].best,
        resize[0].spread * 100.0,
        resize[1].spread * 100.0
    );
    println!(
        "INFO resize-by-typed-access di_ns={:.2} (Scope::parts and Components::get_mut::<Logger>, no hook; spread {:.1}%)",
        resize[3].best,
        resize[3].spread * 100.0
    );
    let render = time(
        "render only",
        &mut [
            &mut || {
                for _ in 0..ITERATIONS {
                    black_box(black_box(&mut plain).render());
                }
            },
            &mut || {
                for _ in 0..ITERATIONS {
                    black_box(black_box(&mut scope).render());
                }
            },
            &mut || {
                for _ in 0..ITERATIONS {
                    black_box(resolved::render(black_box(&mut resolved)));
                }
            },
        ],
    );
    println!(
        "INFO render-only plain_ns={:.1} di_ns={:.1} (spread plain={:.1}% di={:.1}%)",
        render[0].best,
        render[1].best,
        render[0].spread * 100.0,
        render[1].spread * 100.0
    );
    println!(
        "VARIANT resolved-in-advance use_ns={:.1} resize_ns={:.2} render_ns={:.1} (spread {:.1}% {:.1}% {:.1}%)",
        both[2].best,
        resize[2].best,
        render[2].best,
        both[2].spread * 100.0,
        resize[2].spread * 100.0,
        render[2].spread * 100.0
    );

    if !consistent {
        println!("measurements inconsistent");
        std::process::exit(1);
    }
}
