//! How much the position of the stack and the moment of a measurement move the time of one
//! resize plus one rendering, for the hand-written floor, for this build and for
//! `attach-components`.
//!
//! The three workloads of the `versus` binary's `use` row are measured with the stack pointer
//! moved down by 0 to 3840 bytes in steps of 256, sixteen positions, in a shuffled order, and
//! the whole round three times. Nothing else changes: the same code, the same windows, the same
//! heap. A position that is slow by itself is slow in all three rounds; a disturbance of the
//! machine is slow in one. The program prints, per workload,
//!
//! - `POSITION <workload> <bytes>: ..`: the three times of one position, in the order taken;
//! - `POSITIONS <workload>: ..`: how far the best times of the positions are apart, and how far
//!   the three times of one position are apart.
//!
//! On the machine this was written on the best times of the positions were 2.5 to 3 ns apart
//! for each of the three workloads, and the times of one position 1 to 2.5 ns in the median and
//! up to 5 ns. Both are larger than the difference between the two builds that `versus` is asked
//! about,
//! which is why `measure::timing::Bench::in_placements` takes a row at several positions and
//! several times before it reports the fastest. Scans that visited the positions in order,
//! once, showed stretches that were 5 ns slower, at other positions in every scan: moments of
//! the machine, not positions.
//!
//! `cargo +stable build --release` in `research/attach/versus`, then
//! `target\release\positions.exe` (two minutes).

#![forbid(unsafe_code)]

use std::fmt::Write;
use std::hint::black_box;

use components_core::WindowOps as _;
use editor_core::WindowOps as _;
use measure::alloc::Counting;
use measure::timing::Bench;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How many positions of the stack are measured, 256 bytes apart.
const POSITIONS: usize = 16;
/// How often every position is measured.
const ROUNDS: usize = 3;

/// The floor: what the four mods of this build do to a window, written by hand.
struct Plain {
    _clock: mod_clock::Clock,
    bar: mod_statusbar::StatusBar,
    logger: mod_logger::Logger,
    window: editor_core::Window,
}

impl Plain {
    fn new(mut window: editor_core::Window) -> Plain {
        window.theme = editor_core::Theme::Dark;
        let logger = mod_logger::Logger::new(None);
        let mut bar = mod_statusbar::StatusBar::new(None);
        bar.segments.push("clock".to_string());
        Plain { _clock: mod_clock::Clock::new(None), bar, logger, window }
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.window.size = (width, height);
        self.logger.resizes += 1;
    }

    fn render(&self) -> String {
        let mut out = String::with_capacity(64);
        let theme = match self.window.theme {
            editor_core::Theme::Light => "light",
            editor_core::Theme::Dark => "dark",
        };
        let _ = write!(out, "{} {}x{} {theme}", self.window.title, self.window.size.0, self.window.size.1);
        let _ = write!(out, " resizes={}", self.logger.resizes);
        out.push(' ');
        self.bar.render_into(&mut out);
        out
    }
}

#[inline(always)]
fn size_of_round(round: u32) -> (u32, u32) {
    (640 + (round & 1), black_box(480))
}

fn our_registry() -> di::Registry {
    let mut builder = di::Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, None);
    mod_statusbar::register(&mut builder, None);
    mod_clock::register(&mut builder, None);
    builder.build()
}

fn their_registry() -> components_di::Registry {
    let mut registry = components_di::Registry::new();
    components_mod_theme::register(&mut registry);
    components_mod_logger::register(&mut registry, None);
    components_mod_statusbar::register(&mut registry, None);
    components_mod_clock::register(&mut registry, None);
    registry
}

/// Runs `f` with `N` more bytes of the stack in use.
#[inline(never)]
fn lower<const N: usize>(f: &mut dyn FnMut()) {
    let mut pad = [0u8; N];
    black_box(&mut pad);
    f();
    black_box(&mut pad);
}

/// Runs `f` with `256 * position` more bytes of the stack in use.
fn at(position: usize, f: &mut dyn FnMut()) {
    match position {
        0 => lower::<0>(f),
        1 => lower::<256>(f),
        2 => lower::<512>(f),
        3 => lower::<768>(f),
        4 => lower::<1024>(f),
        5 => lower::<1280>(f),
        6 => lower::<1536>(f),
        7 => lower::<1792>(f),
        8 => lower::<2048>(f),
        9 => lower::<2304>(f),
        10 => lower::<2560>(f),
        11 => lower::<2816>(f),
        12 => lower::<3072>(f),
        13 => lower::<3328>(f),
        14 => lower::<3584>(f),
        _ => lower::<3840>(f),
    }
}

fn report(workload: &str, times: &[Vec<f64>]) {
    let (mut bests, mut spreads) = (Vec::new(), Vec::new());
    for (position, rounds) in times.iter().enumerate() {
        let best = rounds.iter().copied().fold(f64::MAX, f64::min);
        let worst = rounds.iter().copied().fold(0.0, f64::max);
        let shown: Vec<String> = rounds.iter().map(|time| format!("{time:.1}")).collect();
        println!("POSITION {workload} {:>4}: {} ns", position * 256, shown.join(" "));
        bests.push(best);
        spreads.push(worst - best);
    }
    bests.sort_by(f64::total_cmp);
    spreads.sort_by(f64::total_cmp);
    println!(
        "POSITIONS {workload}: the best time of a position is between {:.1} and {:.1} ns, {:.1} ns apart; the \
         {ROUNDS} times of one position are {:.1} ns apart in the median and {:.1} ns at most",
        bests[0],
        bests[POSITIONS - 1],
        bests[POSITIONS - 1] - bests[0],
        spreads[POSITIONS / 2],
        spreads[POSITIONS - 1]
    );
}

fn main() {
    measure::launch::settle();
    let bench = Bench::new();
    let ours = our_registry();
    let cx = ours.cx();
    let theirs = their_registry();
    let mut plain = Plain::new(editor_core::Window::new("main"));
    let mut our_window = cx.create(editor_core::Window::new("main"));
    let mut their_window = theirs.create(components_core::Window::new("main"));

    // Per workload and position, the time of every round.
    let mut times: [Vec<Vec<f64>>; 3] = std::array::from_fn(|_| vec![Vec::new(); POSITIONS]);
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    for _ in 0..ROUNDS {
        // The positions in a shuffled order, so that a slow moment does not look like a slow
        // stretch of positions.
        let mut order: Vec<usize> = (0..POSITIONS).collect();
        for last in (1..POSITIONS).rev() {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            order.swap(last, (state >> 33) as usize % (last + 1));
        }
        for position in order {
            at(position, &mut || {
                let floor = bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    plain.resize(width, height);
                    black_box(plain.render());
                });
                let attach = bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    our_window.resize(cx, width, height);
                    black_box(our_window.render(cx));
                });
                let components = bench.time_each(|round| {
                    let (width, height) = size_of_round(round);
                    their_window.resize(width, height);
                    black_box(their_window.render());
                });
                times[0][position].push(floor.best);
                times[1][position].push(attach.best);
                times[2][position].push(components.best);
            });
        }
    }
    report("plain", &times[0]);
    report("attach", &times[1]);
    report("components", &times[2]);
    println!("INFO {}", bench.summary());
}
