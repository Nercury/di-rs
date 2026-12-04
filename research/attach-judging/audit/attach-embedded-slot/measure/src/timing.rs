//! Timing on a shared machine: seven runs of a million iterations, each set in a fresh process.
//!
//! What was observed here before any number could be trusted (2026-11-26, Windows 11, AMD Ryzen
//! AI 9 HX 370: four fast cores and eight slower ones), with a loop that allocates and frees 24
//! bytes, which takes 19 to 20 ns when all is well:
//!
//! - While the other candidate builds were running their own measurements, a busy process ran
//!   at full speed for the first 3.0 seconds of its life and about 1.5 times slower from then
//!   on, in each of six probes. A new thread in that process was slow as well; a new process was
//!   fast again. With the machine otherwise idle the same probe stayed at full speed. A harness
//!   that times its workloads one after another in one process therefore measured its first
//!   workloads fast and the later ones slow, by a factor that depended on what else was running.
//! - The other builds also slow a run down by 1.5 to 4 times, for seconds or minutes at a time.
//! - What allocating code costs depends on the state of the system allocator, by a factor of up
//!   to nine. The 24-byte loop took 20 ns in one process and a steady 40 to 190 ns in others.
//!   Creating and dropping four 24-byte mods took 90 ns per round when this program was started
//!   directly and 285 ns when it was started through `cargo run`, with the same binary and
//!   arguments, every time: cargo's environment variables are enough to shift the process heap.
//!   With at least 18 live blocks of every small size, which is when Windows starts to serve a
//!   size from its low-fragmentation front end, the 24-byte loop took 19 to 21 ns in 14 of 14
//!   processes. Even then a window with all its mods went from 132 to 301 ns after the first
//!   run of one set and stayed there.
//!
//! So each set is timed by a child process that lives for less than 3 seconds. The child first
//! allocates, and keeps, a few dozen blocks of every small size, a different number in each
//! pass, so that the sizes the workloads use come from the front end and no workload is judged
//! by one accident of the heap. It brackets the set with a calibration loop that does not
//! allocate. A child that finds the machine busy before its set says so, and the parent tries
//! again a moment later. A set counts when its median run is within 10% of its fastest, so that
//! one disturbed run does not discard it, and both calibrations are within 20% of the fastest
//! calibration any child has seen: the calibration itself varies by a few percent, and the slow
//! states start at 1.5 times. Workloads are timed in passes, one set of each per pass, and
//! report the fastest set that counts.
//!
//! The parent reports each set on stderr as it arrives, so a long wait for a free machine shows.

use std::hint::black_box;
use std::process::Command;
use std::time::{Duration, Instant};

pub const ITERATIONS: u32 = 1_000_000;
const RUNS: usize = 7;
/// A set counts only when its median run is within this fraction of its fastest run,
const TOLERANCE: f64 = 0.10;
/// and the calibrations around it are within this fraction of the fastest calibration seen.
const MACHINE_TOLERANCE: f64 = 0.20;
/// Sets a workload may add after the passes while none of its sets counts.
const MAX_EXTRA_SETS: usize = 3;
/// How long a parent pauses when a child found the machine busy, and how many such pauses one
/// bench may spend before its sets are timed regardless.
const BUSY_PAUSE: Duration = Duration::from_millis(400);
const BUSY_PAUSES: u32 = 300;
/// When a child that is asked to measure as an old process starts.
const SLOW_PHASE_START: Duration = Duration::from_millis(3600);
/// How many blocks of each small size the children of one pass keep alive; the passes cycle
/// through these. Windows serves a size from its low-fragmentation front end once 18 blocks of
/// it are alive.
const PRIMINGS: [usize; 5] = [32, 36, 40, 48, 64];
/// The sizes that are primed: every eighth byte up to this.
const PRIMED_UP_TO: usize = 128;

/// Collects the runs of the one workload a child times.
#[derive(Default)]
pub struct Timer {
    runs: Vec<f64>,
}

impl Timer {
    /// Times seven runs of `run(ITERATIONS)`.
    pub fn time(&mut self, mut run: impl FnMut(u32)) {
        for _ in 0..RUNS {
            let start = Instant::now();
            run(ITERATIONS);
            self.runs.push(start.elapsed().as_nanos() as f64 / f64::from(ITERATIONS));
        }
    }
}

/// A named workload: its setup, and one call to [`Timer::time`].
pub struct Workload {
    pub name: String,
    run: Box<dyn FnOnce(&mut Timer)>,
}

impl Workload {
    pub fn new(name: impl Into<String>, run: impl FnOnce(&mut Timer) + 'static) -> Self {
        Workload { name: name.into(), run: Box::new(run) }
    }
}

/// How fast the core is that this process runs on right now: nanoseconds for a thousand steps
/// of a multiply-and-add chain, in which each step waits for the one before. It touches no
/// memory, so the state of the heap does not show in it.
fn calibrate() -> f64 {
    const STEPS: u64 = 1_000_000;
    (0..5)
        .map(|_| {
            let start = Instant::now();
            let mut state = black_box(1_u64);
            for _ in 0..STEPS {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            }
            black_box(state);
            start.elapsed().as_nanos() as f64 / (STEPS / 1000) as f64
        })
        .fold(f64::MAX, f64::min)
}

/// What a child is asked for beyond the workload's name.
#[derive(Clone, Copy, Default)]
pub struct ChildOptions {
    /// Measure after the full-speed phase of the process is over.
    slow_phase: bool,
    /// Give up before timing when the calibration is too far above this.
    full_speed: Option<f64>,
    /// How many blocks of each small size to allocate first, and keep.
    priming: usize,
}

impl ChildOptions {
    /// Reads the options from the arguments that follow the workload's name.
    pub fn parse(args: &[&str]) -> Option<ChildOptions> {
        let mut options = ChildOptions::default();
        let mut args = args.iter();
        while let Some(&arg) = args.next() {
            match arg {
                "--slow-phase" => options.slow_phase = true,
                "--full-speed" => options.full_speed = Some(args.next()?.parse().ok()?),
                "--priming" => options.priming = args.next()?.parse().ok()?,
                _ => return None,
            }
        }
        Some(options)
    }
}

/// The child side: times `workload` and prints one line for the parent.
pub fn run_child(born: Instant, workload: Workload, options: ChildOptions) {
    if options.slow_phase {
        std::thread::sleep(SLOW_PHASE_START.saturating_sub(born.elapsed()));
    }
    let sizes = (8..=PRIMED_UP_TO).step_by(8);
    let priming: Vec<Vec<u8>> =
        sizes.flat_map(|size| (0..options.priming).map(move |_| Vec::with_capacity(black_box(size)))).collect();
    let before = calibrate();
    if options.full_speed.is_some_and(|full_speed| before > full_speed * (1.0 + MACHINE_TOLERANCE)) {
        println!("BUSY {before}");
        return;
    }
    let mut timer = Timer::default();
    (workload.run)(&mut timer);
    let after = calibrate();
    drop(priming);
    let runs: Vec<String> = timer.runs.iter().map(f64::to_string).collect();
    println!("SET {before} {after} {} {}", born.elapsed().as_millis(), runs.join(" "));
}

/// One set, as its child reported it. Times are nanoseconds per iteration.
#[derive(Clone)]
pub struct Set {
    pub best: f64,
    pub median: f64,
    pub worst: f64,
    /// The calibration before and after the runs.
    pub calibration: (f64, f64),
    /// The age of the child when it finished.
    pub finished: Duration,
}

impl Set {
    fn parse(line: &str) -> Option<Set> {
        let mut fields = line.strip_prefix("SET ")?.split(' ');
        let before: f64 = fields.next()?.parse().ok()?;
        let after: f64 = fields.next()?.parse().ok()?;
        let finished = Duration::from_millis(fields.next()?.parse().ok()?);
        let mut runs: Vec<f64> = fields.map(|field| field.parse().ok()).collect::<Option<_>>()?;
        if runs.len() != RUNS {
            return None;
        }
        runs.sort_by(f64::total_cmp);
        Some(Set {
            best: runs[0],
            median: runs[RUNS / 2],
            worst: runs[RUNS - 1],
            calibration: (before, after),
            finished,
        })
    }

    /// `(median - best) / best`: how far the typical run is from the fastest.
    pub fn spread(&self) -> f64 {
        (self.median - self.best) / self.best
    }

    /// Whether the runs agree and the machine was at `full_speed` before and after them.
    fn counts(&self, full_speed: f64) -> bool {
        let (before, after) = self.calibration;
        self.spread() <= TOLERANCE && before.max(after) <= full_speed * (1.0 + MACHINE_TOLERANCE)
    }
}

/// The parent side: runs workloads in child processes, in interleaved passes.
pub struct Bench {
    /// What to pass a child before the workload's name.
    child_args: Vec<String>,
    slow_phase: bool,
    /// The pauses this bench may still spend on waiting for a free machine.
    busy_pauses: u32,
    /// Each workload's name and its sets so far.
    workloads: Vec<(String, Vec<Set>)>,
    /// The fastest calibration any child of this bench has reported.
    full_speed: f64,
}

impl Bench {
    /// `child_args` select, in `main`, the list of workloads the names belong to.
    pub fn new(child_args: &[&str], names: impl IntoIterator<Item = String>) -> Self {
        Bench {
            child_args: child_args.iter().map(|arg| arg.to_string()).collect(),
            slow_phase: false,
            busy_pauses: BUSY_PAUSES,
            workloads: names.into_iter().map(|name| (name, Vec::new())).collect(),
            full_speed: f64::MAX,
        }
    }

    /// Makes the children measure after their first 3 seconds, to show what the same workload
    /// costs in a process that is no longer new. These sets are informative only: nothing waits
    /// for a free machine, and each set's own calibration says how fast the machine was.
    pub fn in_slow_phase(mut self) -> Self {
        self.slow_phase = true;
        self.busy_pauses = 0;
        self
    }

    /// Runs one child for a workload. `None` means the child found the machine busy.
    fn child(&self, index: usize, priming: usize, gated: bool) -> Option<Set> {
        let name = &self.workloads[index].0;
        let exe = std::env::current_exe().expect("the path of this executable");
        let mut command = Command::new(exe);
        command.args(&self.child_args).arg(name).arg("--priming").arg(priming.to_string());
        if self.slow_phase {
            command.arg("--slow-phase");
        }
        if gated {
            command.arg("--full-speed").arg(self.full_speed.to_string());
        }
        let output = command.output().expect("running a child of this executable");
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.starts_with("BUSY") {
            return None;
        }
        let set = stdout.lines().find_map(Set::parse);
        Some(set.unwrap_or_else(|| {
            panic!("the child for {name} printed no set: {stdout}{}", String::from_utf8_lossy(&output.stderr))
        }))
    }

    /// Times one set of a workload, once the machine is free or the bench has waited enough.
    /// `pass` selects how far the child's heap is primed.
    fn set(&mut self, index: usize, pass: usize) {
        let priming = PRIMINGS[pass % PRIMINGS.len()];
        let mut paused = 0;
        let set = loop {
            let gated = self.full_speed != f64::MAX && self.busy_pauses > 0;
            match self.child(index, priming, gated) {
                Some(set) => break set,
                None => {
                    self.busy_pauses -= 1;
                    paused += 1;
                    std::thread::sleep(BUSY_PAUSE);
                }
            }
        };
        self.full_speed = self.full_speed.min(set.calibration.0).min(set.calibration.1);
        eprintln!(
            "measure: {:<28} best={:<8.2} spread={:>5.1}% calibration={:.0}/{:.0} priming={priming} busy_pauses={paused}",
            self.workloads[index].0,
            set.best,
            set.spread() * 100.0,
            set.calibration.0,
            set.calibration.1,
        );
        self.workloads[index].1.push(set);
    }

    fn counting(&self, index: usize) -> impl Iterator<Item = &Set> {
        self.workloads[index].1.iter().filter(|set| set.counts(self.full_speed))
    }

    /// Times every workload once per pass, then repeats the workloads none of whose sets counts.
    pub fn run(&mut self, passes: usize) {
        for pass in 0..passes {
            for index in 0..self.workloads.len() {
                self.set(index, pass);
            }
        }
        if self.slow_phase {
            return;
        }
        for index in 0..self.workloads.len() {
            let mut extra = 0;
            while extra < MAX_EXTRA_SETS && self.counting(index).next().is_none() {
                self.set(index, passes + extra);
                extra += 1;
            }
        }
    }

    fn index(&self, name: &str) -> usize {
        let found = self.workloads.iter().position(|(workload, _)| workload == name);
        found.unwrap_or_else(|| panic!("no workload named {name}"))
    }

    /// The set that is reported for a workload: the fastest one that counts. If none counts, the
    /// fastest one, and `false`.
    pub fn kept(&self, name: &str) -> (&Set, bool) {
        let index = self.index(name);
        let by_best = |a: &&Set, b: &&Set| a.best.total_cmp(&b.best);
        match self.counting(index).min_by(by_best) {
            Some(set) => (set, true),
            None => (self.workloads[index].1.iter().min_by(by_best).expect("a workload is timed at least once"), false),
        }
    }

    /// The reported nanoseconds per iteration.
    pub fn ns(&self, name: &str) -> f64 {
        self.kept(name).0.best
    }

    /// The calibration that stands for full speed.
    pub fn full_speed(&self) -> f64 {
        self.full_speed
    }

    /// The names of the workloads none of whose sets counts.
    pub fn unsettled(&self) -> Vec<&str> {
        let unsettled = |index: &usize| self.counting(*index).next().is_none();
        (0..self.workloads.len()).filter(unsettled).map(|index| self.workloads[index].0.as_str()).collect()
    }

    pub fn detail(&self, name: &str) -> String {
        let (kept, counts) = self.kept(name);
        let index = self.index(name);
        let sets = &self.workloads[index].1;
        let bests: Vec<String> = sets.iter().map(|set| format!("{:.1}", set.best)).collect();
        format!(
            "best={:.2} median={:.2} worst={:.2} spread={:.1}% calibration={:.0}/{:.0} child_ms={} sets={} counting={}{} (best of each set: {})",
            kept.best,
            kept.median,
            kept.worst,
            kept.spread() * 100.0,
            kept.calibration.0,
            kept.calibration.1,
            kept.finished.as_millis(),
            sets.len(),
            self.counting(index).count(),
            if counts { "" } else { " UNSETTLED" },
            bests.join(" "),
        )
    }
}
