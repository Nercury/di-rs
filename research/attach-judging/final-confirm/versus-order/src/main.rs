//! A second build of the comparison that research/attach/versus makes, to see whether its
//! result depends on the build of the measuring program or on the order of its rows.
//!
//! The fixer of the build found that one form of the comparison program put `attach-components`
//! 9 ns higher than three other forms did, and concluded that a difference between the two
//! designs counts only if it shows in more than one build of the program that measures it. This
//! is such a build, written apart from `versus`: the same workloads (one resize plus one
//! rendering of the scenario's window with all four mods, on this build, on `attach-components`
//! and on each side's hand-written floor; one emit with one and with three hooks at equal work),
//! the same harness (`measure::timing` of the build under test, eight placements, the fastest
//! reported), but the four measurements of a row are taken in an order given on the command
//! line. `versus` always measures `attach` before `attach-components`, in a heap that keeps
//! more blocks alive with every measurement; if that favoured the side that comes first, the
//! result would turn with the order.
//!
//! `cargo +stable build --release -p versus-order`, then `target\release\versus-order.exe`
//! (order: attach floor, attach, components floor, components) and
//! `target\release\versus-order.exe theirs-first` (the reverse). Like `versus`, the program
//! starts itself again pinned to one fast core.
//!
//! Lines: `RESULT versus-order use order=.. attach_plain_ns=.. attach_ns=.. components_plain_ns=..
//! components_ns=..` and `RESULT versus-order emit hooks=N order=.. attach_ns=.. components_ns=..`.

#![forbid(unsafe_code)]

use std::hint::black_box;

use components_core::WindowOps as _;
use editor_core::WindowOps as _;
use measure::alloc::Counting;
use measure::timing::{Bench, Timing};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The build under test: the scenario's registry, its hand-written floor and the emit probe, as
/// in research/attach/versus/src/main.rs.
mod ours {
    use std::fmt::Write;

    use di::{Builder, Event, Registry};
    use editor_core::{Theme, Window};
    use mod_clock::Clock;
    use mod_logger::Logger;
    use mod_statusbar::StatusBar;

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

    struct Part<const N: usize>(u64);

    /// Three mods of `Probe` with a child each; the first `hooks` of them hook the event.
    pub fn probe_registry(hooks: usize) -> Registry {
        fn part<const N: usize>(builder: &mut Builder, hooked: bool) {
            let attached = builder.attach(|_, probe: &mut Probe| Part::<N>(probe.seed + N as u64));
            if hooked {
                attached.on::<Sum>(|_, probe, part, sum| *sum += probe.seed + part.0);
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

    fn shown(self) -> String {
        format!("{:.2}{}", self.fastest.best, if self.fastest.doubt().is_some() { "?" } else { "" })
    }
}

/// Runs the measurements in `order` and returns their results in the order they are listed in.
fn in_order<const N: usize>(order: [usize; N], mut steps: [Box<dyn FnMut() -> Placed + '_>; N]) -> [Placed; N] {
    let mut results: [Option<Placed>; N] = [None; N];
    for index in order {
        results[index] = Some(steps[index]());
    }
    results.map(|result| result.expect("every measurement is in the order"))
}

fn main() {
    measure::launch::settle();
    let theirs_first = std::env::args().skip(1).any(|argument| argument == "theirs-first");
    let order_name = if theirs_first { "theirs-first" } else { "ours-first" };
    let bench = Bench::new();

    // The scenario: a window with all four mods on both sides, and each side's floor.
    let our_registry = ours::registry();
    let cx = our_registry.cx();
    let mut our_window = cx.create(editor_core::Window::new("main"));
    let mut our_plain = ours::Plain::new(editor_core::Window::new("main"));
    let their_registry = theirs::registry();
    let mut their_window = their_registry.create(components_core::Window::new("main"));
    let mut their_plain = theirs::Plain::new(components_core::Window::new("main"));

    our_window.resize(cx, 1024, 768);
    our_plain.resize(1024, 768);
    their_window.resize(1024, 768);
    their_plain.resize(1024, 768);
    let texts = [our_window.render(cx), our_plain.render(), their_window.render(), their_plain.render()];
    println!("INFO versus-order renders: `{}`", texts[0]);
    if texts.iter().any(|text| *text != texts[0]) {
        println!("INFO versus-order MISMATCH: the four renderings differ: {texts:?}");
        std::process::exit(1);
    }

    // The row the target was set on: one resize plus one rendering.
    let order = if theirs_first { [3, 2, 1, 0] } else { [0, 1, 2, 3] };
    let [our_floor, our_use, their_floor, their_use] = in_order(
        order,
        [
            Box::new(|| {
                Placed::take(&bench, || {
                    bench.time_each(|round| {
                        let (width, height) = size_of_round(round);
                        our_plain.resize(width, height);
                        black_box(our_plain.render());
                    })
                })
            }),
            Box::new(|| {
                Placed::take(&bench, || {
                    bench.time_each(|round| {
                        let (width, height) = size_of_round(round);
                        our_window.resize(cx, width, height);
                        black_box(our_window.render(cx));
                    })
                })
            }),
            Box::new(|| {
                Placed::take(&bench, || {
                    bench.time_each(|round| {
                        let (width, height) = size_of_round(round);
                        their_plain.resize(width, height);
                        black_box(their_plain.render());
                    })
                })
            }),
            Box::new(|| {
                Placed::take(&bench, || {
                    bench.time_each(|round| {
                        let (width, height) = size_of_round(round);
                        their_window.resize(width, height);
                        black_box(their_window.render());
                    })
                })
            }),
        ],
    );
    println!(
        "RESULT versus-order use order={order_name} attach_plain_ns={} attach_ns={} components_plain_ns={} components_ns={}",
        our_floor.shown(),
        our_use.shown(),
        their_floor.shown(),
        their_use.shown()
    );
    let (ours, theirs) =
        (our_use.fastest.best - our_floor.fastest.best, their_use.fastest.best - their_floor.fastest.best);
    println!(
        "INFO versus-order use order={order_name}: attach {ours:+.2} ns over its floor, components {theirs:+.2} ns over \
         its floor; attach minus components {:+.2} ns in time, {:+.2} ns in what each adds; slowest placements: \
         {:.2} {:.2} {:.2} {:.2}",
        our_use.fastest.best - their_use.fastest.best,
        ours - theirs,
        our_floor.slowest,
        our_use.slowest,
        their_floor.slowest,
        their_use.slowest
    );

    // One emit at equal work, with one and with three hooks.
    for hooks in [1, 3] {
        let registry = ours::probe_registry(hooks);
        let probe_cx = registry.cx();
        let probe = probe_cx.create(ours::Probe { seed: 1 });
        let mut sum = 0;
        let their_probe_registry = theirs::probe_registry(hooks);
        let mut their_probe = their_probe_registry.create(theirs::Probe { seed: 1 });
        let mut their_sum = theirs::Sum(0);
        let order = if theirs_first { [1, 0] } else { [0, 1] };
        let [attach, components] = in_order(
            order,
            [
                Box::new(|| {
                    Placed::take(&bench, || {
                        bench.time_each(|_| black_box(&probe).emit::<ours::Sum>(black_box(probe_cx), &mut sum))
                    })
                }),
                Box::new(|| {
                    Placed::take(&bench, || bench.time_each(|_| black_box(&mut their_probe).emit(&mut their_sum)))
                }),
            ],
        );
        black_box((sum, their_sum.0));
        println!(
            "RESULT versus-order emit hooks={hooks} order={order_name} attach_ns={} components_ns={}",
            attach.shown(),
            components.shown()
        );
    }
    println!("INFO {}", bench.summary());
}
