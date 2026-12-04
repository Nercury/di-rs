//! The timing loop shared by the measurement binaries.
//!
//! One *run* times [`ITERATIONS`] iterations of an operation, in batches: the inputs of a batch
//! are built outside the timed region, then each is passed to the operation and the result is
//! dropped, both inside it. A measurement is [`RUNS`] runs and reports the best one. A measurement
//! whose runs spread more than [`MAX_SPREAD`] is taken again, up to [`ATTEMPTS`] times, and the
//! attempt with the least spread is the one reported.
//!
//! The machine this was written on has four fast and eight compact cores, and a thread that moves
//! to a compact core runs about 1.5 times slower; other work on the same core slows allocations
//! by a similar factor. So every run is bracketed by a fixed calibration loop (multiplications,
//! then allocations of the sizes the scenario uses), and a run is thrown away when that loop took
//! more than [`SLOW_CORE`] times its fastest time so far, before or after the run. At most
//! [`RUNS`] runs are thrown away per attempt; runs kept after that make the result doubtful, and
//! [`Timing::doubt`] says so.

use std::cell::Cell;
use std::hint::black_box;
use std::time::{Duration, Instant};

pub const BATCH: usize = 1024;
pub const BATCHES: usize = 1024;
pub const ITERATIONS: usize = BATCH * BATCHES;
pub const RUNS: usize = 7;
pub const MAX_SPREAD: f64 = 0.10;
pub const ATTEMPTS: usize = 4;
pub const SLOW_CORE: f64 = 1.15;
/// An allocation pair that costs more multiplications than this marks the slow heap described in
/// [`crate::launch`]. On the machine this was written on a pair costs 24 to 27 multiplications
/// when the heap is in its normal state, and from 40 to 190 when it is not.
pub const SLOW_HEAP: f64 = 33.0;

const CALIBRATION_STEPS: u32 = 100_000;
/// The sizes one calibration round allocates, holds together and frees: the ones the editor
/// scenario allocates for a window with all four mods.
const CALIBRATION_SIZES: [usize; 12] = [24, 8, 64, 8, 64, 32, 5, 96, 32, 64, 8, 24];
const CALIBRATION_ROUNDS: u32 = 400;
const CALIBRATION_PAIRS: u32 = CALIBRATION_ROUNDS * CALIBRATION_SIZES.len() as u32;

/// Nanoseconds per iteration over the runs of the reported attempt.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub best: f64,
    pub median: f64,
    pub worst: f64,
    /// How many times the measurement was taken.
    pub attempts: usize,
    /// How many of the runs were kept although the calibration around them was slow.
    pub doubtful_runs: usize,
    /// The slowest calibration around the runs, as multiples of the fastest calibration seen: the
    /// multiplications, then the allocations.
    pub slowdown: (f64, f64),
}

impl Timing {
    /// `(worst - best) / best` over the runs.
    pub fn spread(&self) -> f64 {
        (self.worst - self.best) / self.best
    }

    /// Why the result should not be trusted, if there is a reason.
    pub fn doubt(&self) -> Option<String> {
        if self.doubtful_runs > 0 {
            Some(format!(
                "{} of {RUNS} runs were taken while the calibration was slow (multiplications x{:.2}, allocations x{:.2})",
                self.doubtful_runs, self.slowdown.0, self.slowdown.1
            ))
        } else if self.spread() > MAX_SPREAD {
            Some(format!("the runs spread more than {:.0}%", MAX_SPREAD * 100.0))
        } else {
            None
        }
    }
}

/// One pass of the calibration loop: the nanoseconds of a chain of [`CALIBRATION_STEPS`]
/// multiplications, which shows a slower core, and of [`CALIBRATION_ROUNDS`] rounds of
/// allocations and frees, which also shows shared caches and a slow heap.
fn calibration_pass() -> (f64, f64) {
    let start = Instant::now();
    let mut state = 1u64;
    for step in 0..u64::from(CALIBRATION_STEPS) {
        state = black_box(state.wrapping_mul(6364136223846793005).wrapping_add(step));
    }
    black_box(state);
    let multiplied = start.elapsed();
    for _ in 0..CALIBRATION_ROUNDS {
        let mut blocks = CALIBRATION_SIZES.map(|size| Vec::<u8>::with_capacity(black_box(size)));
        black_box(&mut blocks);
    }
    let allocated = start.elapsed() - multiplied;
    (multiplied.as_nanos() as f64, allocated.as_nanos() as f64)
}

/// The nanoseconds of one multiplication step and of one allocation pair, each the fastest of a
/// few calibration passes.
pub fn step_and_pair() -> (f64, f64) {
    let (mut multiplications, mut allocations) = (f64::MAX, f64::MAX);
    for _ in 0..50 {
        let (multiplied, allocated) = calibration_pass();
        multiplications = multiplications.min(multiplied);
        allocations = allocations.min(allocated);
    }
    (multiplications / f64::from(CALIBRATION_STEPS), allocations / f64::from(CALIBRATION_PAIRS))
}

/// Takes measurements and remembers how fast the fastest calibration seen so far was.
pub struct Bench {
    /// Fastest time of a whole calibration pass, in nanoseconds.
    fastest: Cell<f64>,
    /// Fastest times of its two halves.
    fastest_halves: Cell<(f64, f64)>,
    /// The value of `fastest` when the first measurement finished.
    fastest_at_first_result: Cell<Option<f64>>,
    discarded: Cell<usize>,
}

impl Bench {
    pub fn new() -> Bench {
        let bench = Bench {
            fastest: Cell::new(f64::MAX),
            fastest_halves: Cell::new((f64::MAX, f64::MAX)),
            fastest_at_first_result: Cell::new(None),
            discarded: Cell::new(0),
        };
        for _ in 0..200 {
            bench.calibrate();
        }
        bench
    }

    /// The fastest of three calibration passes, as the nanoseconds of its two halves: how fast
    /// this thread runs now.
    fn calibrate(&self) -> (f64, f64) {
        let mut best = (f64::MAX, f64::MAX);
        for _ in 0..3 {
            let pass = calibration_pass();
            if pass.0 + pass.1 < best.0 + best.1 {
                best = pass;
            }
            let (multiplications, allocations) = self.fastest_halves.get();
            self.fastest_halves.set((multiplications.min(pass.0), allocations.min(pass.1)));
        }
        self.fastest.set(self.fastest.get().min(best.0 + best.1));
        best
    }

    /// Times `op` plus the drop of its result. `input` builds one input, outside the timed region.
    pub fn time<I, O>(&self, mut input: impl FnMut() -> I, mut op: impl FnMut(I) -> O) -> Timing {
        let mut inputs: Vec<I> = Vec::with_capacity(BATCH);
        let mut run = |batches: usize| -> f64 {
            let mut elapsed = Duration::ZERO;
            for _ in 0..batches {
                inputs.extend((0..BATCH).map(|_| input()));
                let start = Instant::now();
                for input in inputs.drain(..) {
                    let mut output = op(black_box(input));
                    // By reference, and dropped where it is: the result stays where the operation
                    // put it, as in a caller that keeps it, and the drop has to read it back.
                    black_box(&mut output);
                }
                elapsed += start.elapsed();
            }
            elapsed.as_nanos() as f64 / (batches * BATCH) as f64
        };
        run(BATCHES / 8); // warm-up
        let mut kept: Option<Timing> = None;
        let mut attempts = 0;
        while attempts < ATTEMPTS && kept.is_none_or(|kept| kept.doubt().is_some()) {
            attempts += 1;
            // A run counts only if the calibration was fast before and after it. After `RUNS`
            // discards in one attempt the remaining runs are taken as they come, so that a machine
            // without a free fast core still finishes; the result then says so.
            let mut patience = RUNS;
            let mut doubtful_runs = 0;
            let mut slowest = (0.0f64, 0.0f64);
            let mut runs: [f64; RUNS] = std::array::from_fn(|_| {
                loop {
                    let before = self.calibrate();
                    let ns = run(BATCHES);
                    let after = self.calibrate();
                    let fast = (before.0 + before.1).max(after.0 + after.1) <= self.fastest.get() * SLOW_CORE;
                    if !fast && patience > 0 {
                        patience -= 1;
                        self.discarded.set(self.discarded.get() + 1);
                        continue;
                    }
                    doubtful_runs += usize::from(!fast);
                    slowest = (slowest.0.max(before.0).max(after.0), slowest.1.max(before.1).max(after.1));
                    return ns;
                }
            });
            runs.sort_by(f64::total_cmp);
            let (multiplications, allocations) = self.fastest_halves.get();
            let timing = Timing {
                best: runs[0],
                median: runs[RUNS / 2],
                worst: runs[RUNS - 1],
                attempts,
                doubtful_runs,
                slowdown: (slowest.0 / multiplications, slowest.1 / allocations),
            };
            // Fewer doubtful runs first, then the smaller spread.
            if kept.is_none_or(|kept| (timing.doubtful_runs, timing.spread()) < (kept.doubtful_runs, kept.spread())) {
                kept = Some(timing);
            }
        }
        if self.fastest_at_first_result.get().is_none() {
            self.fastest_at_first_result.set(Some(self.fastest.get()));
        }
        Timing { attempts, ..kept.expect("at least one attempt ran") }
    }

    /// One line about the conditions the measurements ran under.
    pub fn summary(&self) -> String {
        let fastest = self.fastest.get();
        let (multiplications, allocations) = self.fastest_halves.get();
        let (step, pair) = (multiplications / f64::from(CALIBRATION_STEPS), allocations / f64::from(CALIBRATION_PAIRS));
        let mut line = format!(
            "calibration: fastest pass {:.0} us ({CALIBRATION_STEPS} multiplications {:.0} us, \
             {CALIBRATION_PAIRS} allocation pairs {pair:.1} ns each); {} run(s) discarded and repeated \
             because a pass took more than {SLOW_CORE} times that before or after the run",
            fastest / 1e3,
            multiplications / 1e3,
            self.discarded.get()
        );
        if let Some(early) = self.fastest_at_first_result.get()
            && early > fastest * 1.05
        {
            line.push_str(&format!(
                "; WARNING: the first results were taken when the fastest pass was {:.0} us, so in a slower state: \
                 run again",
                early / 1e3
            ));
        }
        if pair > SLOW_HEAP * step {
            line.push_str(&format!(
                "; WARNING: an allocation pair costs {:.0} multiplications, the heap is in its slow state and every \
                 timing with allocations is inflated (see measure::launch)",
                pair / step
            ));
        }
        line
    }
}

impl Default for Bench {
    fn default() -> Bench {
        Bench::new()
    }
}
