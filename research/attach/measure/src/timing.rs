//! The timing loop shared by the measurement binaries.
//!
//! One *run* times [`ITERATIONS`] iterations of an operation. [`Bench::time`] does it in batches:
//! the inputs of a batch are built outside the timed region, then each is passed to the operation
//! and the result is dropped, both inside it. [`Bench::time_each`] times an operation on state
//! that stays. A measurement is [`RUNS`] runs and reports the best one. A measurement whose
//! median run is more than [`MAX_SPREAD`] slower than its best is taken again, up to [`ATTEMPTS`]
//! times, and the attempt with the least spread is the one reported. The median is compared, not
//! the slowest run: other work on the machine makes single runs 10 to 40% slower, and the fastest
//! run can be trusted when most of the runs agree with it.
//!
//! The machine this was written on has four fast and eight compact cores, and a thread that moves
//! to a compact core runs about 1.5 times slower; other work on the same core slows allocations
//! by a similar factor. So every run is bracketed by a fixed calibration loop (multiplications,
//! then allocations of the sizes the scenario uses), and a run is thrown away when that loop took
//! more than [`SLOW_CORE`] times its fastest time so far, before or after the run. At most
//! [`RUNS`] runs are thrown away per attempt; runs kept after that make the result doubtful, and
//! [`Timing::doubt`] says so.
//!
//! The system heap answers at different speeds depending on its state (see [`crate::launch`]).
//! A [`Bench`] therefore first allocates [`PRIMING`] blocks of every small size and frees every
//! other one. The blocks that stay are more than Windows needs to serve a size from its
//! low-fragmentation front end, and the holes between them leave room in the runs of blocks that
//! exist, so that a workload neither needs a new run nor empties one. The calibration reports
//! what an allocation costs in multiplications, so that a slow heap shows.
//!
//! That is not enough. A state of the heap can be slow for one workload alone, for as long as
//! the workload runs, while the calibration and every other workload are served at full speed:
//! creating and dropping one 24-byte block took 32 ns in two processes of one executable and 21
//! ns in a third, and a workload of ten blocks took 223 or 440 ns depending on whether the
//! bench kept one more block of every size alive. [`Bench::in_heap_states`] therefore takes a
//! measurement of a workload that allocates in several states, which differ in how many blocks
//! of every small size the bench keeps alive ([`HEAP_SHIFTS`]), and returns the fastest. The
//! caller prints the slowest state next to it, so that a row the heap moves is seen as one.
//!
//! Two more things move a result by more than the differences this package is asked about, and
//! neither shows in the spread of the runs of one measurement.
//!
//! One is where and when a measurement is taken within a process. The same row (one resize plus
//! one rendering of the scenario's window, 78 ns) taken sixteen times at sixteen positions of
//! the stack, three times over in a shuffled order, differed by up to 3 ns between positions
//! and by 1 to 2.5 ns, at times 5, between repeats at one position (the `positions` binary of
//! the `versus` workspace). [`Bench::in_placements`] therefore takes a measurement [`PLACEMENTS`]
//! times, at as many positions of the stack, [`STACK_STEP`] bytes apart, and in the three states
//! of the heap, and returns the fastest. A row that is compared with another one is taken that
//! way.
//!
//! The other is the build of the measuring program, and nothing in this module removes it. Four
//! builds of one comparison, which measured the same crates compiled with the same options and
//! differed in a few lines of `main` or in how many units `main` was compiled in, put the same
//! workload of `attach-components` at 24, 15, 13 and 16 ns above its floor, and that of this
//! build at 16, 15, 18 and 16 ns. The first of them repeated its 24 ns in eight processes, four
//! of them linked at other addresses. Moving the stack in a fifth build did not reproduce the
//! difference; its cause was not found. A difference between two designs counts when it shows
//! in more than one build of the program that measures it.

use std::cell::{Cell, RefCell};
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
/// How many blocks of each size from 8 to [`PRIMED_UP_TO`] bytes a bench allocates first; it
/// keeps every other one.
pub const PRIMING: usize = 128;
pub const PRIMED_UP_TO: usize = 256;
/// How many more blocks of each of those sizes a bench keeps alive before each further
/// measurement of [`Bench::in_heap_states`]. With the state it starts in, that is three states.
pub const HEAP_SHIFTS: [usize; 2] = [3, 13];
/// How many placements [`Bench::in_placements`] takes a measurement in.
pub const PLACEMENTS: usize = 8;
/// How many bytes further down the stack each placement runs than the one before it. The eight
/// positions span 7 KiB, more than a page, and take each alignment that a frame can have
/// within a cache line twice.
pub const STACK_STEP: usize = 1008;

const CALIBRATION_STEPS: u32 = 100_000;
/// The sizes one calibration round allocates, holds together and frees: the ones the editor
/// scenario allocates for a window with all four mods and for one rendering, twice.
const CALIBRATION_SIZES: [usize; 12] = [32, 5, 96, 32, 64, 64, 32, 5, 96, 32, 64, 64];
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
    /// `(median - best) / best` over the runs: how far the typical run is from the fastest.
    pub fn spread(&self) -> f64 {
        (self.median - self.best) / self.best
    }

    /// Why the result should not be trusted, if there is a reason.
    pub fn doubt(&self) -> Option<String> {
        if self.doubtful_runs > 0 {
            Some(format!(
                "{} of {RUNS} runs were taken while the calibration was slow (multiplications x{:.2}, allocations x{:.2})",
                self.doubtful_runs, self.slowdown.0, self.slowdown.1
            ))
        } else if self.spread() > MAX_SPREAD {
            Some(format!("the median run is more than {:.0}% slower than the fastest", MAX_SPREAD * 100.0))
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
    /// Fastest time of the multiplications of a calibration pass, in nanoseconds: how fast the
    /// core is when nothing disturbs it.
    fastest_multiplied: Cell<f64>,
    /// Fastest time of the allocations of a calibration pass, in any state of the heap.
    fastest_allocated: Cell<f64>,
    /// The same in the state the heap is in now: what the calibration around a run is held
    /// against.
    state_allocated: Cell<f64>,
    /// The value of `fastest_multiplied` when the first measurement finished.
    multiplied_at_first_result: Cell<Option<f64>>,
    discarded: Cell<usize>,
    /// Live blocks of every small size with holes between them, and the ones added to move the
    /// heap to another state; kept until the bench is dropped.
    kept: RefCell<Vec<Vec<u8>>>,
}

impl Bench {
    pub fn new() -> Bench {
        let sizes = (8..=PRIMED_UP_TO).step_by(8);
        let blocks: Vec<Vec<u8>> =
            sizes.flat_map(|size| (0..PRIMING).map(move |_| Vec::with_capacity(black_box(size)))).collect();
        let priming = blocks.into_iter().step_by(2).collect();
        let bench = Bench {
            fastest_multiplied: Cell::new(f64::MAX),
            fastest_allocated: Cell::new(f64::MAX),
            state_allocated: Cell::new(f64::MAX),
            multiplied_at_first_result: Cell::new(None),
            discarded: Cell::new(0),
            kept: RefCell::new(priming),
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
            self.fastest_multiplied.set(self.fastest_multiplied.get().min(pass.0));
            self.fastest_allocated.set(self.fastest_allocated.get().min(pass.1));
            self.state_allocated.set(self.state_allocated.get().min(pass.1));
        }
        best
    }

    /// Takes a measurement in several states of the system heap: as it is, and after each of
    /// [`HEAP_SHIFTS`] more blocks of every small size were added to the ones the bench keeps.
    /// Returns the timing of the fastest state and the best run of the slowest one.
    pub fn in_heap_states(&self, mut measure: impl FnMut() -> Timing) -> (Timing, f64) {
        let mut fastest = measure();
        let mut slowest = fastest.best;
        for more in HEAP_SHIFTS {
            self.keep_more(more);
            let timing = measure();
            slowest = slowest.max(timing.best);
            if timing.best < fastest.best {
                fastest = timing;
            }
        }
        (fastest, slowest)
    }

    /// Moves the heap to another state: keeps `more` further blocks of every small size alive.
    fn keep_more(&self, more: usize) {
        let sizes = (8..=PRIMED_UP_TO).step_by(8);
        let blocks = sizes.flat_map(|size| (0..more).map(move |_| Vec::with_capacity(black_box(size))));
        self.kept.borrow_mut().extend(blocks);
        // The allocations of the calibration may be served at another speed in this state: what
        // counts as an undisturbed calibration is found again.
        self.state_allocated.set(f64::MAX);
        for _ in 0..50 {
            self.calibrate();
        }
    }

    /// Takes a measurement in [`PLACEMENTS`] placements: at as many positions of the stack,
    /// [`STACK_STEP`] bytes apart, and in the three states of the heap of
    /// [`Bench::in_heap_states`], which change after every third position. Returns the timing
    /// of the fastest placement and the best run of the slowest one.
    ///
    /// For every row that is compared with another one: positions and repeats moved such rows
    /// by up to 5 ns (see the module documentation).
    pub fn in_placements(&self, mut measure: impl FnMut() -> Timing) -> (Timing, f64) {
        let mut found: Option<(Timing, f64)> = None;
        for placement in 0..PLACEMENTS {
            if placement > 0 && placement % 3 == 0 {
                self.keep_more(HEAP_SHIFTS[placement / 3 - 1]);
            }
            let mut taken = None;
            let mut take = || taken = Some(measure());
            match placement {
                0 => lower::<0>(&mut take),
                1 => lower::<{ STACK_STEP }>(&mut take),
                2 => lower::<{ 2 * STACK_STEP }>(&mut take),
                3 => lower::<{ 3 * STACK_STEP }>(&mut take),
                4 => lower::<{ 4 * STACK_STEP }>(&mut take),
                5 => lower::<{ 5 * STACK_STEP }>(&mut take),
                6 => lower::<{ 6 * STACK_STEP }>(&mut take),
                _ => lower::<{ 7 * STACK_STEP }>(&mut take),
            }
            let timing = taken.expect("the measurement was taken");
            found = Some(match found {
                Some((fastest, slowest)) if fastest.best <= timing.best => (fastest, slowest.max(timing.best)),
                // The fastest so far is not the slowest so far, or it is and stays so.
                Some((_, slowest)) => (timing, slowest),
                None => (timing, timing.best),
            });
        }
        found.expect("there is at least one placement")
    }

    /// Times `op` plus the drop of its result. `input` builds one input, outside the timed region.
    pub fn time<I, O>(&self, mut input: impl FnMut() -> I, mut op: impl FnMut(I) -> O) -> Timing {
        let mut inputs: Vec<I> = Vec::with_capacity(BATCH);
        self.measure(|batches| {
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
        })
    }

    /// Times `op` on state that the closure keeps between iterations. `op` gets the number of
    /// the iteration within its run.
    pub fn time_each(&self, mut op: impl FnMut(u32)) -> Timing {
        self.measure(|batches| {
            let iterations = (batches * BATCH) as u32;
            let start = Instant::now();
            for iteration in 0..iterations {
                op(iteration);
            }
            start.elapsed().as_nanos() as f64 / f64::from(iterations)
        })
    }

    /// Takes one measurement. `run(batches)` times `batches * BATCH` iterations and returns the
    /// nanoseconds of one.
    fn measure(&self, mut run: impl FnMut(usize) -> f64) -> Timing {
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
                    let undisturbed = self.fastest_multiplied.get() + self.state_allocated.get();
                    let fast = (before.0 + before.1).max(after.0 + after.1) <= undisturbed * SLOW_CORE;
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
            let timing = Timing {
                best: runs[0],
                median: runs[RUNS / 2],
                worst: runs[RUNS - 1],
                attempts,
                doubtful_runs,
                slowdown: (slowest.0 / self.fastest_multiplied.get(), slowest.1 / self.state_allocated.get()),
            };
            // Fewer doubtful runs first, then the smaller spread.
            if kept.is_none_or(|kept| (timing.doubtful_runs, timing.spread()) < (kept.doubtful_runs, kept.spread())) {
                kept = Some(timing);
            }
        }
        if self.multiplied_at_first_result.get().is_none() {
            self.multiplied_at_first_result.set(Some(self.fastest_multiplied.get()));
        }
        Timing { attempts, ..kept.expect("at least one attempt ran") }
    }

    /// The nanoseconds of one multiplication step and of one allocation pair of the calibration,
    /// each at its fastest.
    fn step_and_pair(&self) -> (f64, f64) {
        (
            self.fastest_multiplied.get() / f64::from(CALIBRATION_STEPS),
            self.fastest_allocated.get() / f64::from(CALIBRATION_PAIRS),
        )
    }

    /// Whether an allocation costs so many multiplications that the heap is in its slow state.
    pub fn heap_is_slow(&self) -> bool {
        let (step, pair) = self.step_and_pair();
        pair > SLOW_HEAP * step
    }

    /// One line about the conditions the measurements ran under.
    pub fn summary(&self) -> String {
        let (multiplied, allocated) = (self.fastest_multiplied.get(), self.fastest_allocated.get());
        let (step, pair) = self.step_and_pair();
        let mut line = format!(
            "calibration: fastest pass {:.0} us ({CALIBRATION_STEPS} multiplications {:.0} us, \
             {CALIBRATION_PAIRS} allocation pairs {pair:.1} ns each, {:.0} multiplications); {} run(s) discarded and \
             repeated because a pass took more than {SLOW_CORE} times that before or after the run",
            (multiplied + allocated) / 1e3,
            multiplied / 1e3,
            pair / step,
            self.discarded.get()
        );
        if let Some(early) = self.multiplied_at_first_result.get()
            && early > multiplied * 1.05
        {
            line.push_str(&format!(
                "; WARNING: the first results were taken when the fastest multiplications took {:.0} us, so on a \
                 slower core: run again",
                early / 1e3
            ));
        }
        if self.heap_is_slow() {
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

/// Runs `f` with `N` more bytes of the stack in use, so that every frame of what `f` calls lies
/// that much lower (rounded to the alignment of the stack).
#[inline(never)]
fn lower<const N: usize>(f: &mut dyn FnMut()) {
    // Opaque to the optimizer before and after the call, so that the bytes stay reserved.
    let mut pad = [0u8; N];
    black_box(&mut pad);
    f();
    black_box(&mut pad);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timing(best: f64) -> Timing {
        Timing { best, median: best, worst: best, attempts: 1, doubtful_runs: 0, slowdown: (1.0, 1.0) }
    }

    #[test]
    fn placements_return_the_fastest_and_the_slowest() {
        let bench = Bench::new();
        let orders = [
            [5.0, 3.0, 9.0, 4.0, 3.5, 8.0, 7.0, 6.0],
            [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
            [8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0],
        ];
        for (bests, (fastest, slowest)) in orders.iter().zip([(3.0, 9.0), (1.0, 8.0), (1.0, 8.0)]) {
            let mut next = bests.iter();
            let found = bench.in_placements(|| timing(*next.next().expect("one measurement per placement")));
            assert!(next.next().is_none(), "every placement was measured");
            assert_eq!((found.0.best, found.1), (fastest, slowest));
        }
    }

    #[test]
    fn every_placement_runs_lower_on_the_stack() {
        let bench = Bench::new();
        let mut positions = Vec::new();
        bench.in_placements(|| {
            let marker = 0u8;
            positions.push(black_box(&raw const marker) as usize);
            timing(1.0)
        });
        assert_eq!(positions.len(), PLACEMENTS);
        for pair in positions.windows(2) {
            // The step, rounded up to the alignment of the stack: the padding is not optimized away.
            let step = pair[0] - pair[1];
            assert!((STACK_STEP..STACK_STEP + 32).contains(&step), "placements are {step} bytes apart");
        }
    }
}
