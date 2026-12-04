//! What using a window with its mods costs in this build and in `attach-components`, like for
//! like: one program that links both, one harness, one process, the same core and the same
//! state of the heap.
//!
//! Step 1 set a target for this build: a resize plus a rendering should cost less on top of the
//! hand-written floor than the 23 ns recorded for `attach-components`. That number came from
//! another harness, taken with the sibling hyperthread busy, and the scenario of
//! `attach-components` does more per rendering (its status bar emits an event of its own that
//! its clock hooks). A time from this build's own harness cannot be held against it, so this
//! program measures both sides under the same conditions and counts what each side does.
//!
//! - `RESULT versus emit hooks=N ..`: one emit on a small parent with three children, of which
//!   N hook the event. The same work on both sides: every hook adds the parent's seed and its
//!   child's value to a sum. `attach` is a shared event, `attach_mut` an exclusive one;
//!   `attach-components` has one kind, which lends everything mutably.
//! - `RESULT versus resize ..`: one resize of the scenario's window with all four mods: one emit
//!   and one hook on both sides, next to the same assignment written by hand.
//! - `RESULT versus render ..`: one rendering into a new `String`. Here it is one emit and two
//!   hooks; in `attach-components` two emits and three hooks.
//! - `RESULT versus use ..`: one resize plus one rendering, the row the target was set on.
//! - `VERDICT ..`: what the rows say about the target.
//!
//! The two windows render the same text from the same base data, so their times can be held
//! against each other directly. Each side also has its own hand-written floor (`Plain`), which
//! does what that side's mods do; the two floors are written differently and came out up to
//! 3 ns apart, which is why the verdict looks at the times as well as at what each side adds to
//! its floor.
//!
//! Timing follows `measure::timing` of the build this belongs to: 1,048,576 iterations per run,
//! the best of 7 runs, every run bracketed by a calibration; every row is taken in eight
//! placements (positions of the stack and states of the heap) and reports the fastest. A `?`
//! marks a time the harness would not trust. The `INFO .. slowest` lines show what a single
//! measurement could have reported.
//!
//! One build of this program is one draw. Measured once per row, a first form of it put
//! `attach-components` at 24 ns above its floor in every process; the same form with a few
//! lines added to `main`, with the windows taken out of a tuple, or compiled as one unit put
//! it at 16, 15 and 13 ns, and this build between 14 and 19 ns in all four (`measure::timing`).
//! The verdict below held in every build but that first one, and in the separate programs of
//! the audit of this build.
//!
//! Commands, from `research/attach/versus` (a workspace of its own, because it needs the sibling
//! directory `research/attach-components`):
//!
//! - `cargo +stable build --release`, then `target\release\versus.exe`. As for `measure`, start
//!   the executable itself; on Windows it runs again in a process pinned to one fast core.
//!   Arguments select rows: `versus.exe use`.
//! - `target\release\positions.exe`, built by the same command: how far the position of the
//!   stack and the moment move the time of a resize plus a rendering, for both builds.

#![forbid(unsafe_code)]

use std::hint::black_box;

use components_core::WindowOps as _;
use editor_core::WindowOps as _;
use measure::alloc::Counting;
use measure::timing::{Bench, MAX_SPREAD, PLACEMENTS, Timing};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// This build: the scenario's registry, its hand-written floor, and the emit probe.
mod ours {
    use std::fmt::Write;

    use di::{Builder, Event, EventMut, Registry};
    use editor_core::{Theme, Window};
    use mod_clock::Clock;
    use mod_logger::Logger;
    use mod_statusbar::StatusBar;

    /// What the four mods do to a window, written as one struct with direct calls.
    pub struct Plain {
        _clock: Clock,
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
            Plain { _clock: Clock::new(None), bar, logger, window }
        }

        pub fn resize(&mut self, width: u32, height: u32) {
            self.window.size = (width, height);
            self.logger.resizes += 1;
        }

        pub fn render(&self) -> String {
            let mut out = String::with_capacity(64);
            let theme = match self.window.theme {
                Theme::Light => "light",
                Theme::Dark => "dark",
            };
            let _ = write!(out, "{} {}x{} {theme}", self.window.title, self.window.size.0, self.window.size.1);
            let _ = write!(out, " resizes={}", self.logger.resizes);
            out.push(' ');
            self.bar.render_into(&mut out);
            out
        }
    }

    /// All four mods, without sinks.
    pub fn registry() -> Registry {
        let mut builder = Builder::new();
        mod_theme::register(&mut builder);
        mod_logger::register(&mut builder, None);
        mod_statusbar::register(&mut builder, None);
        mod_clock::register(&mut builder, None);
        builder.build()
    }

    pub struct Probe {
        pub seed: u64,
    }

    pub enum Sum {}

    impl Event for Sum {
        type Parent = Probe;
        type Args<'a> = u64;
    }

    pub enum SumMut {}

    impl EventMut for SumMut {
        type Parent = Probe;
        type Args<'a> = u64;
    }

    struct Part<const N: usize>(u64);

    /// Three mods of `Probe` with a child each; the first `hooks` of them hook both events.
    pub fn probe_registry(hooks: usize) -> Registry {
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
        builder.build()
    }
}

/// `attach-components`: the same three things, written against its crates.
mod theirs {
    use std::fmt::Write;

    use components_core::{Theme, Window};
    use components_di::Registry;
    use components_mod_clock::Clock;
    use components_mod_logger::Logger;
    use components_mod_statusbar::StatusBar;

    /// The floor of that build: its clock also counts how often the status bar renders.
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
            Plain { clock: Clock::new(None), bar, logger, window }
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

    /// All four mods, without sinks.
    pub fn registry() -> Registry {
        let mut registry = Registry::new();
        components_mod_theme::register(&mut registry);
        components_mod_logger::register(&mut registry, None);
        components_mod_statusbar::register(&mut registry, None);
        components_mod_clock::register(&mut registry, None);
        registry
    }

    pub struct Probe {
        pub seed: u64,
    }

    pub struct Sum(pub u64);

    struct Part<const N: usize>(u64);

    /// Three mods of `Probe` with a component each; the first `hooks` of them hook `Sum`.
    pub fn probe_registry(hooks: usize) -> Registry {
        fn part<const N: usize>(registry: &mut Registry, hooked: bool) {
            let attached = registry.attach(|_, probe: &mut Probe| Part::<N>(probe.seed + N as u64));
            if hooked {
                attached.on(|probe, part, sum: &mut Sum| sum.0 += probe.seed + part.0);
            }
        }
        let mut registry = Registry::new();
        part::<1>(&mut registry, hooks > 0);
        part::<2>(&mut registry, hooks > 1);
        part::<3>(&mut registry, hooks > 2);
        registry
    }
}

/// The size a use workload resizes to; it alternates so that the rendering changes.
#[inline(always)]
fn size_of_round(round: u32) -> (u32, u32) {
    (640 + (round & 1), black_box(480))
}

/// One measured workload: the fastest placement, and the best run of the slowest one.
#[derive(Clone, Copy)]
struct Placed {
    fastest: Timing,
    slowest: f64,
}

impl Placed {
    fn take(bench: &Bench, measure: impl FnMut() -> Timing) -> Placed {
        let (fastest, slowest) = bench.in_placements(measure);
        Placed { fastest, slowest }
    }

    fn ns(self) -> f64 {
        self.fastest.best
    }

    /// The time, with a `?` if the harness would not trust it.
    fn shown(self) -> String {
        format!("{:.2}{}", self.fastest.best, if self.fastest.doubt().is_some() { "?" } else { "" })
    }
}

/// The four times of one scenario row.
struct Row {
    our_floor: Placed,
    ours: Placed,
    their_floor: Placed,
    theirs: Placed,
}

impl Row {
    /// What this build adds to its floor.
    fn our_extra(&self) -> f64 {
        self.ours.ns() - self.our_floor.ns()
    }

    /// What `attach-components` adds to its floor.
    fn their_extra(&self) -> f64 {
        self.theirs.ns() - self.their_floor.ns()
    }

    fn print(&self, name: &str, our_work: &str, their_work: &str) {
        println!(
            "RESULT versus {name} attach_plain_ns={} attach_ns={} components_plain_ns={} components_ns={}",
            self.our_floor.shown(),
            self.ours.shown(),
            self.their_floor.shown(),
            self.theirs.shown()
        );
        println!(
            "INFO versus {name}: attach {:+.2} ns over its floor ({our_work}), components {:+.2} ns over its floor \
             ({their_work})",
            self.our_extra(),
            self.their_extra()
        );
        // What a harness that measured in one placement could have reported instead.
        println!(
            "INFO versus {name} slowest of {PLACEMENTS} placements: attach_plain_ns={:.2} attach_ns={:.2} \
             components_plain_ns={:.2} components_ns={:.2}; a single placement can put attach between {:+.1} and \
             {:+.1} ns over its floor and components between {:+.1} and {:+.1} ns",
            self.our_floor.slowest,
            self.ours.slowest,
            self.their_floor.slowest,
            self.theirs.slowest,
            self.ours.ns() - self.our_floor.slowest,
            self.ours.slowest - self.our_floor.ns(),
            self.theirs.ns() - self.their_floor.slowest,
            self.theirs.slowest - self.their_floor.ns()
        );
    }
}

fn main() {
    measure::launch::settle();
    let only: Vec<String> = std::env::args().skip(1).collect();
    let wanted = |name: &str| only.is_empty() || only.iter().any(|wanted| wanted == name);
    let bench = Bench::new();

    // One emit, the same work on both sides.
    let mut emits = Vec::new();
    for hooks in [0, 1, 3] {
        if !wanted("emit") {
            break;
        }
        let registry = ours::probe_registry(hooks);
        let cx = registry.cx();
        let mut probe = cx.create(ours::Probe { seed: 1 });
        let mut sum = 0;
        let shared =
            Placed::take(&bench, || bench.time_each(|_| black_box(&probe).emit::<ours::Sum>(black_box(cx), &mut sum)));
        let exclusive = Placed::take(&bench, || {
            bench.time_each(|_| black_box(&mut probe).emit_mut::<ours::SumMut>(black_box(cx), &mut sum))
        });

        let registry = theirs::probe_registry(hooks);
        let mut their_probe = registry.create(theirs::Probe { seed: 1 });
        let mut their_sum = theirs::Sum(0);
        let components = Placed::take(&bench, || bench.time_each(|_| black_box(&mut their_probe).emit(&mut their_sum)));
        black_box((sum, their_sum.0));
        println!(
            "RESULT versus emit hooks={hooks} attach_ns={} attach_mut_ns={} components_ns={}",
            shared.shown(),
            exclusive.shown(),
            components.shown()
        );
        emits.push((shared.ns(), exclusive.ns(), components.ns()));
    }

    // The scenario: a window with all four mods on both sides, and each side's floor.
    let our_registry = ours::registry();
    let cx = our_registry.cx();
    let mut our_window = cx.create(editor_core::Window::new("main"));
    let mut our_plain = ours::Plain::new(editor_core::Window::new("main"));
    let their_registry = theirs::registry();
    let mut their_window = their_registry.create(components_core::Window::new("main"));
    let mut their_plain = theirs::Plain::new(components_core::Window::new("main"));

    // All four render the same text after the same steps, so they do the same visible work.
    our_window.resize(cx, 1024, 768);
    our_plain.resize(1024, 768);
    their_window.resize(1024, 768);
    their_plain.resize(1024, 768);
    let texts = [our_window.render(cx), our_plain.render(), their_window.render(), their_plain.render()];
    println!("INFO versus renders: `{}`", texts[0]);
    if texts.iter().any(|text| *text != texts[0]) {
        println!("INFO versus MISMATCH: the four renderings differ: {texts:?}");
        std::process::exit(1);
    }

    if wanted("resize") {
        let resize = Row {
            our_floor: Placed::take(&bench, || {
                bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    black_box(&mut our_plain).resize(width, height);
                })
            }),
            ours: Placed::take(&bench, || {
                bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    black_box(&mut our_window).resize(cx, width, height);
                })
            }),
            their_floor: Placed::take(&bench, || {
                bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    black_box(&mut their_plain).resize(width, height);
                })
            }),
            theirs: Placed::take(&bench, || {
                bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    black_box(&mut their_window).resize(width, height);
                })
            }),
        };
        resize.print("resize", "1 emit, 1 hook", "1 emit, 1 hook");
    }

    if wanted("render") {
        let render = Row {
            our_floor: Placed::take(&bench, || bench.time_each(|_| drop(black_box(black_box(&our_plain).render())))),
            ours: Placed::take(&bench, || bench.time_each(|_| drop(black_box(black_box(&our_window).render(cx))))),
            their_floor: Placed::take(&bench, || {
                bench.time_each(|_| drop(black_box(black_box(&mut their_plain).render())))
            }),
            theirs: Placed::take(&bench, || {
                bench.time_each(|_| drop(black_box(black_box(&mut their_window).render())))
            }),
        };
        render.print("render", "1 emit, 2 hooks", "2 emits, 3 hooks");
    }

    if wanted("use") {
        let used = Row {
            our_floor: Placed::take(&bench, || {
                bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    our_plain.resize(width, height);
                    black_box(our_plain.render());
                })
            }),
            ours: Placed::take(&bench, || {
                bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    our_window.resize(cx, width, height);
                    black_box(our_window.render(cx));
                })
            }),
            their_floor: Placed::take(&bench, || {
                bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    their_plain.resize(width, height);
                    black_box(their_plain.render());
                })
            }),
            theirs: Placed::take(&bench, || {
                bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    their_window.resize(width, height);
                    black_box(their_window.render());
                })
            }),
        };
        used.print("use", "2 emits, 3 hooks", "3 emits, 4 hooks");

        // The target: a resize plus a rendering that costs less than in components. It is met
        // only if this build is faster in time and adds less to its own floor, each by more
        // than the harness can tell apart: a tenth of what a side adds, and at least one
        // nanosecond.
        let (ours, theirs) = (used.our_extra(), used.their_extra());
        let resolution = (ours.max(theirs) * MAX_SPREAD).max(1.0);
        let faster = used.ours.ns() < used.theirs.ns() - resolution;
        let adds_less = ours < theirs - resolution;
        let verdict = if faster && adds_less { "MET" } else { "NOT MET" };
        let compare = |ours: f64, theirs: f64| {
            if ours < theirs - resolution {
                "below"
            } else if ours <= theirs + resolution {
                "equal to"
            } else {
                "above"
            }
        };
        println!(
            "VERDICT versus use-time target (a resize plus a rendering that costs less than in components): {verdict}: \
             in time attach is {} components ({:.1} against {:.1} ns), in what it adds to its own floor {} \
             components ({ours:+.1} against {theirs:+.1} ns); the harness resolves {resolution:.1} ns; attach does 2 \
             emits and 3 hooks in that time, components 3 emits and 4 hooks",
            compare(used.ours.ns(), used.theirs.ns()),
            used.ours.ns(),
            used.theirs.ns(),
            compare(ours, theirs)
        );
    }
    if let [_, (shared_one, exclusive_one, components_one), (shared_three, exclusive_three, components_three)] =
        emits[..]
    {
        println!(
            "VERDICT versus at equal work: one emit with one hook costs attach {shared_one:.2} ns (exclusive \
             {exclusive_one:.2}) and components {components_one:.2} ns; every further hook {:.2} ns ({:.2}) against \
             {:.2} ns",
            (shared_three - shared_one) / 2.0,
            (exclusive_three - exclusive_one) / 2.0,
            (components_three - components_one) / 2.0
        );
    }
    println!("INFO {}", bench.summary());
}
