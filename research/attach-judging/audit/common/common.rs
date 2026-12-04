//! Uniform audit harness shared by the four candidate adapters (judge-audit scratch code).
//!
//! Protocol, identical for every candidate:
//! - create+drop: the title `String` ("main") is built outside the timed region, in batches of
//!   1024. Inside: build the Window value from it, run the registry/create, drop the result
//!   (children, window, title free).
//! - 1,048,576 iterations per run, 7 runs, best reported; every run is bracketed by a calibration
//!   (a dependent multiply chain, and allocation pairs of the scenario's sizes); a run taken while
//!   either calibration was slow is thrown away and repeated.
//! - allocator modes: `sys` = the system heap (primed so the low-fragmentation front end serves the
//!   small sizes); `pool` = a trivial size-class free-list allocator, so that timings do not depend
//!   on the state of the Windows heap. Counts are taken in `sys` mode.
#![allow(dead_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell, UnsafeCell};
use std::fmt::Write as _;
use std::hint::black_box;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- allocator

static COUNTING: AtomicBool = AtomicBool::new(false);
static POOL_ON: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

const ARENA_BYTES: usize = 64 << 20;
const CLASSES: usize = 65; // blocks of 16..=1024 bytes, in steps of 16

struct Pool {
    base: usize,
    end: usize,
    bump: usize,
    free: [usize; CLASSES],
}
struct PoolCell(UnsafeCell<Pool>);
// The harness is single-threaded.
unsafe impl Sync for PoolCell {}
static POOL: PoolCell = PoolCell(UnsafeCell::new(Pool { base: 0, end: 0, bump: 0, free: [0; CLASSES] }));

pub struct Alloc;

#[inline(always)]
fn poolable(layout: &Layout) -> bool {
    layout.size() <= 1024 && layout.align() <= 16
}

#[inline(always)]
unsafe fn pool_alloc(size: usize) -> *mut u8 {
    unsafe {
        let pool = &mut *POOL.0.get();
        let class = (size + 15) >> 4;
        let head = pool.free[class];
        if head != 0 {
            pool.free[class] = *(head as *const usize);
            return head as *mut u8;
        }
        if pool.base == 0 {
            let base = System.alloc(Layout::from_size_align_unchecked(ARENA_BYTES, 16)) as usize;
            pool.base = base;
            pool.bump = base;
            pool.end = base + ARENA_BYTES;
        }
        let at = pool.bump;
        let bytes = class << 4;
        if at + bytes > pool.end {
            return std::ptr::null_mut();
        }
        pool.bump = at + bytes;
        at as *mut u8
    }
}

#[inline(always)]
unsafe fn in_pool(ptr: *mut u8) -> bool {
    unsafe {
        let pool = &*POOL.0.get();
        let at = ptr as usize;
        at >= pool.base && at < pool.end
    }
}

#[inline(always)]
unsafe fn pool_free(ptr: *mut u8, size: usize) {
    unsafe {
        let pool = &mut *POOL.0.get();
        let class = (size + 15) >> 4;
        *(ptr as *mut usize) = pool.free[class];
        pool.free[class] = ptr as usize;
    }
}

unsafe impl GlobalAlloc for Alloc {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
        }
        unsafe {
            if POOL_ON.load(Relaxed) && poolable(&layout) {
                return pool_alloc(layout.size());
            }
            System.alloc(layout)
        }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if COUNTING.load(Relaxed) {
            FREES.fetch_add(1, Relaxed);
        }
        unsafe {
            if in_pool(ptr) {
                return pool_free(ptr, layout.size());
            }
            System.dealloc(ptr, layout)
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.load(Relaxed) {
            REALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(new_size.saturating_sub(layout.size()), Relaxed);
        }
        unsafe {
            let pooled = in_pool(ptr);
            if !pooled && !POOL_ON.load(Relaxed) {
                return System.realloc(ptr, layout, new_size);
            }
            let new_layout = Layout::from_size_align_unchecked(new_size, layout.align());
            let new = if POOL_ON.load(Relaxed) && poolable(&new_layout) {
                pool_alloc(new_size)
            } else {
                System.alloc(new_layout)
            };
            if !new.is_null() {
                std::ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size));
                if pooled { pool_free(ptr, layout.size()) } else { System.dealloc(ptr, layout) }
            }
            new
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub allocs: usize,
    pub reallocs: usize,
    pub frees: usize,
    pub bytes: usize,
}

impl Counts {
    /// Calls to alloc and realloc.
    pub fn events(&self) -> usize {
        self.allocs + self.reallocs
    }
}

pub fn count<R>(f: impl FnOnce() -> R) -> (R, Counts) {
    for counter in [&ALLOCS, &REALLOCS, &FREES, &BYTES] {
        counter.store(0, Relaxed);
    }
    COUNTING.store(true, Relaxed);
    let result = f();
    COUNTING.store(false, Relaxed);
    (
        result,
        Counts {
            allocs: ALLOCS.load(Relaxed),
            reallocs: REALLOCS.load(Relaxed),
            frees: FREES.load(Relaxed),
            bytes: BYTES.load(Relaxed),
        },
    )
}

pub fn set_pool(on: bool) {
    POOL_ON.store(on, Relaxed);
}

pub fn pool_is_on() -> bool {
    POOL_ON.load(Relaxed)
}

// ---------------------------------------------------------------- calibration

/// ns per 1000 steps of a dependent multiply-add chain: how fast this core is right now.
pub fn cal_mul() -> f64 {
    const STEPS: u64 = 200_000;
    let mut best = f64::MAX;
    for _ in 0..3 {
        let start = Instant::now();
        let mut state = black_box(1u64);
        for _ in 0..STEPS {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        }
        black_box(state);
        best = best.min(start.elapsed().as_nanos() as f64 / (STEPS as f64 / 1000.0));
    }
    best
}

pub const SCENARIO_SIZES: [usize; 8] = [5, 8, 16, 24, 32, 64, 96, 128];

/// ns per allocation pair, cycling over the sizes the scenario allocates.
pub fn cal_pair() -> f64 {
    const ROUNDS: usize = 600;
    let mut best = f64::MAX;
    for _ in 0..3 {
        let start = Instant::now();
        for _ in 0..ROUNDS {
            for size in SCENARIO_SIZES {
                let mut block = Vec::<u8>::with_capacity(black_box(size));
                black_box(&mut block);
            }
        }
        best = best.min(start.elapsed().as_nanos() as f64 / (ROUNDS * SCENARIO_SIZES.len()) as f64);
    }
    best
}

/// ns per allocation pair of one size.
pub fn pair_of(size: usize) -> f64 {
    const ROUNDS: usize = 20_000;
    let mut best = f64::MAX;
    for _ in 0..3 {
        let start = Instant::now();
        for _ in 0..ROUNDS {
            let mut block = Vec::<u8>::with_capacity(black_box(size));
            black_box(&mut block);
        }
        best = best.min(start.elapsed().as_nanos() as f64 / ROUNDS as f64);
    }
    best
}

// ---------------------------------------------------------------- timing

pub const BATCH: usize = 1024;
pub const BATCHES: usize = 1024;
pub const ITERATIONS: usize = BATCH * BATCHES;
pub const RUNS: usize = 7;
const MUL_TOLERANCE: f64 = 1.06;
const PAIR_TOLERANCE: f64 = 1.20;
const MAX_SPREAD: f64 = 0.10;
const ATTEMPTS: usize = 2;
/// Consecutive calibrations with slow allocation pairs (and a fast core) after which the process
/// gives up: the system heap has gone into its slow state.
const SLOW_HEAP_LIMIT: usize = 16;

#[derive(Clone, Copy, Debug)]
pub struct Stat {
    pub best: f64,
    pub median: f64,
    pub worst: f64,
    pub attempts: usize,
    pub discarded: usize,
    /// Runs kept although a calibration around them was slow.
    pub doubtful: usize,
}

impl Stat {
    pub fn spread(&self) -> f64 {
        (self.worst - self.best) / self.best
    }
    pub fn flag(&self) -> &'static str {
        if self.doubtful > 0 {
            "DOUBTFUL"
        } else if self.spread() > MAX_SPREAD {
            "SPREAD"
        } else {
            "ok"
        }
    }
}

pub struct Harness {
    pub candidate: &'static str,
    pub mode: &'static str,
    fastest_mul: Cell<f64>,
    fastest_pair: Cell<f64>,
    slow_heap_streak: Cell<usize>,
    pub only: Vec<String>,
    born: Instant,
}

impl Harness {
    pub fn new(candidate: &'static str, mode: &'static str, only: Vec<String>) -> Harness {
        let harness = Harness {
            candidate,
            mode,
            fastest_mul: Cell::new(f64::MAX),
            fastest_pair: Cell::new(f64::MAX),
            slow_heap_streak: Cell::new(0),
            only,
            born: Instant::now(),
        };
        for _ in 0..30 {
            harness.calibrate();
        }
        harness
    }

    pub fn wanted(&self, name: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|wanted| wanted == name)
    }

    fn calibrate(&self) -> (f64, f64) {
        let now = (cal_mul(), cal_pair());
        self.fastest_mul.set(self.fastest_mul.get().min(now.0));
        self.fastest_pair.set(self.fastest_pair.get().min(now.1));
        // A fast core with slow allocation pairs, again and again: the heap is in its slow state.
        let core_fast = now.0 <= self.fastest_mul.get() * MUL_TOLERANCE;
        let heap_slow = now.1 > self.fastest_pair.get() * 1.5 + 2.0;
        if core_fast && heap_slow {
            self.slow_heap_streak.set(self.slow_heap_streak.get() + 1);
            if self.slow_heap_streak.get() >= SLOW_HEAP_LIMIT {
                println!(
                    "AUDITABORT {} {} the allocator went slow: pair {:.1} ns against {:.1} ns at best, after {:.1} s",
                    self.candidate,
                    self.mode,
                    now.1,
                    self.fastest_pair.get(),
                    self.born.elapsed().as_secs_f64()
                );
                std::process::exit(3);
            }
        } else if core_fast {
            self.slow_heap_streak.set(0);
        }
        now
    }

    pub fn calibration(&self) -> (f64, f64) {
        (self.fastest_mul.get(), self.fastest_pair.get())
    }

    /// Takes the measurement: `run(batches)` returns ns per iteration of one run.
    fn measure(&self, mut run: impl FnMut(usize) -> f64) -> Stat {
        run(BATCHES / 8);
        let mut kept: Option<Stat> = None;
        let mut attempts = 0;
        while attempts < ATTEMPTS && kept.is_none_or(|kept| kept.flag() != "ok") {
            attempts += 1;
            let mut patience = RUNS;
            let mut discarded = 0;
            let mut doubtful = 0;
            let mut runs = [0f64; RUNS];
            for slot in &mut runs {
                loop {
                    let before = self.calibrate();
                    let ns = run(BATCHES);
                    let after = self.calibrate();
                    let fast = before.0.max(after.0) <= self.fastest_mul.get() * MUL_TOLERANCE
                        && before.1.max(after.1) <= self.fastest_pair.get() * PAIR_TOLERANCE + 0.5;
                    if !fast && patience > 0 {
                        patience -= 1;
                        discarded += 1;
                        continue;
                    }
                    doubtful += usize::from(!fast);
                    *slot = ns;
                    break;
                }
            }
            runs.sort_by(f64::total_cmp);
            let stat =
                Stat { best: runs[0], median: runs[RUNS / 2], worst: runs[RUNS - 1], attempts, discarded, doubtful };
            if kept.is_none_or(|kept| (stat.doubtful, stat.spread()) < (kept.doubtful, kept.spread())) {
                kept = Some(stat);
            }
        }
        Stat { attempts, ..kept.expect("one attempt ran") }
    }

    /// Times `op(input)` plus the drop of its result; inputs are built outside the timed region.
    pub fn time_batched<I, O>(&self, mut input: impl FnMut() -> I, mut op: impl FnMut(I) -> O) -> Stat {
        let mut inputs: Vec<I> = Vec::with_capacity(BATCH);
        self.measure(|batches| {
            let mut elapsed = Duration::ZERO;
            for _ in 0..batches {
                inputs.extend((0..BATCH).map(|_| input()));
                let start = Instant::now();
                for input in inputs.drain(..) {
                    let mut output = op(black_box(input));
                    black_box(&mut output);
                }
                elapsed += start.elapsed();
            }
            elapsed.as_nanos() as f64 / (batches * BATCH) as f64
        })
    }

    /// Times `op(iteration)` on state the closure owns.
    pub fn time_inplace(&self, mut op: impl FnMut(u32)) -> Stat {
        self.measure(|batches| {
            let iterations = (batches * BATCH) as u32;
            let start = Instant::now();
            for iteration in 0..iterations {
                op(iteration);
            }
            start.elapsed().as_nanos() as f64 / f64::from(iterations)
        })
    }

    fn line(&self, name: &str, counts: Option<Counts>, stat: Stat) {
        let counts = match counts {
            Some(counts) => format!("allocs={} bytes={}", counts.events(), counts.bytes),
            None => "allocs=- bytes=-".to_string(),
        };
        println!(
            "AUDIT {} {} {name} {counts} ns={:.2} median={:.2} worst={:.2} spread={:.1}% attempts={} discarded={} {}",
            self.candidate,
            self.mode,
            stat.best,
            stat.median,
            stat.worst,
            stat.spread() * 100.0,
            stat.attempts,
            stat.discarded,
            stat.flag(),
        );
    }

    /// One create+drop variant: `open(title)` creates the window-with-mods from a prebuilt title.
    pub fn create<S>(&self, name: &str, open: impl Fn(String) -> S) {
        if !self.wanted(name) {
            return;
        }
        // Counts are of one create and one drop, with the title built before.
        let was_pool = pool_is_on();
        set_pool(false);
        let title = String::from("main");
        let (scope, created) = count(|| open(title));
        let ((), dropped) = count(|| drop(scope));
        set_pool(was_pool);
        let counts = Counts {
            allocs: created.allocs + dropped.allocs,
            reallocs: created.reallocs + dropped.reallocs,
            frees: created.frees + dropped.frees,
            bytes: created.bytes + dropped.bytes,
        };
        // Every allocation of the create is freed again; the drop also frees the title.
        if counts.frees != counts.allocs + 1 {
            println!(
                "AUDITNOTE {} {name}: {} allocs, {} reallocs, {} frees in create+drop (expected allocs+1 frees)",
                self.candidate, counts.allocs, counts.reallocs, counts.frees
            );
        }
        let stat = self.time_batched(|| String::from("main"), &open);
        self.line(name, Some(counts), stat);
    }

    /// A workload without allocation counts.
    pub fn bench(&self, name: &str, op: impl FnMut(u32)) {
        if !self.wanted(name) {
            return;
        }
        let stat = self.time_inplace(op);
        self.line(name, None, stat);
    }

    pub fn bench_batched<I, O>(&self, name: &str, input: impl FnMut() -> I, op: impl FnMut(I) -> O) {
        if !self.wanted(name) {
            return;
        }
        let stat = self.time_batched(input, op);
        self.line(name, None, stat);
    }

    pub fn sizes(&self, handle: usize, window: usize, plain: usize) {
        println!("AUDITSIZE {} handle_bytes={handle} window_bytes={window} plain_bytes={plain}", self.candidate);
    }

    pub fn registration<R>(&self, build: impl FnOnce() -> R) -> R {
        let was_pool = pool_is_on();
        set_pool(false);
        let (registry, counts) = count(build);
        set_pool(was_pool);
        println!(
            "AUDITREG {} allocs={} (alloc {} realloc {}) bytes={} frees={}",
            self.candidate,
            counts.events(),
            counts.allocs,
            counts.reallocs,
            counts.bytes,
            counts.frees
        );
        registry
    }

    pub fn finish(&self) {
        let (mul, pair) = self.calibration();
        println!(
            "AUDITCAL {} {} fastest_mul_per_1000={mul:.1} fastest_pair_ns={pair:.2} process_age_s={:.1} park_loops={} pair_ns_by_size_at_end {}",
            self.candidate,
            self.mode,
            self.born.elapsed().as_secs_f64(),
            PARK_LOOPS.load(Relaxed),
            pairs_by_size()
        );
    }
}

fn pairs_by_size() -> String {
    let pairs: Vec<String> =
        [8usize, 16, 24, 32, 64, 96, 128].iter().map(|&size| format!("{size}:{:.1}", pair_of(size))).collect();
    pairs.join(" ")
}

/// Parses the command line, primes the heap, selects the allocator mode. Returns the harness and
/// the priming blocks, which the caller keeps alive.
pub fn start(candidate: &'static str) -> (Harness, Vec<Vec<u8>>) {
    let mut mode = "sys";
    let mut priming = 48usize;
    let mut only = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--pool" => mode = "pool",
            "--sys" => mode = "sys",
            "--priming" => priming = args.next().and_then(|n| n.parse().ok()).expect("--priming N"),
            // Keeps the sibling hyperthread of this core busy with a pause loop, so that no other
            // process is scheduled there. Start the process pinned to the two logical processors
            // of one core.
            // The same, but the sibling waits in MWAITX (AMD), which gives the core's shared
            // resources back to this thread while the OS still sees the sibling as busy.
            "--park" => {
                std::thread::spawn(|| park_sibling());
            }
            "--spin" => {
                std::thread::spawn(|| {
                    loop {
                        std::hint::spin_loop();
                    }
                });
            }
            other => only.push(other.to_string()),
        }
    }
    // Live blocks of every small size, so that the system heap serves these sizes from its
    // low-fragmentation front end.
    let blocks: Vec<Vec<u8>> = (8..=256usize)
        .step_by(8)
        .flat_map(|size| (0..priming).map(move |_| Vec::with_capacity(black_box(size))))
        .collect();
    println!("AUDITHEAP {candidate} sys priming={priming} pair_ns_by_size {}", pairs_by_size());
    if mode == "pool" {
        set_pool(true);
        println!("AUDITHEAP {candidate} pool pair_ns_by_size {}", pairs_by_size());
    }
    (Harness::new(candidate, mode, only), blocks)
}

// ---------------------------------------------------------------- the common hand-written floor

pub type FloorLog = Rc<RefCell<Vec<String>>>;

pub struct FloorWindow {
    pub title: String,
    pub size: (u32, u32),
    pub dark: bool,
    drop_log: Option<FloorLog>,
}

impl Drop for FloorWindow {
    fn drop(&mut self) {
        if let Some(log) = &self.drop_log {
            log.borrow_mut().push("window".to_string());
        }
    }
}

pub struct FloorLogger {
    pub resizes: u32,
    sink: Option<FloorLog>,
}

impl Drop for FloorLogger {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.borrow_mut().push(format!("logger: closed after {} resizes", self.resizes));
        }
    }
}

pub struct FloorBar {
    pub segments: Vec<String>,
    drop_log: Option<FloorLog>,
}

impl Drop for FloorBar {
    fn drop(&mut self) {
        if let Some(log) = &self.drop_log {
            log.borrow_mut().push("statusbar".to_string());
        }
    }
}

pub struct FloorClock {
    pub ticks: u64,
    drop_log: Option<FloorLog>,
}

impl Drop for FloorClock {
    fn drop(&mut self) {
        if let Some(log) = &self.drop_log {
            log.borrow_mut().push("clock".to_string());
        }
    }
}

/// The m4 behaviour written by hand, the same code in every candidate's audit binary.
pub struct Floor {
    clock: FloorClock,
    bar: FloorBar,
    logger: FloorLogger,
    window: FloorWindow,
}

pub struct FloorConfig {
    pub sink: Option<FloorLog>,
    pub bar_log: Option<FloorLog>,
    pub clock_log: Option<FloorLog>,
}

impl Floor {
    pub fn open(config: &FloorConfig, title: String) -> Floor {
        let window = FloorWindow { title, size: (800, 600), dark: true, drop_log: None };
        let logger = FloorLogger { resizes: 0, sink: config.sink.clone() };
        let mut bar = FloorBar { segments: Vec::new(), drop_log: config.bar_log.clone() };
        bar.segments.push("clock".to_string());
        let clock = FloorClock { ticks: 0, drop_log: config.clock_log.clone() };
        Floor { clock, bar, logger, window }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.window.size = (width, height);
        self.logger.resizes += 1;
    }

    pub fn render(&self) -> String {
        let mut out = String::with_capacity(64);
        let theme = if self.window.dark { "dark" } else { "light" };
        let _ = write!(out, "{} {}x{} {theme}", self.window.title, self.window.size.0, self.window.size.1);
        let _ = write!(out, " resizes={}", self.logger.resizes);
        out.push_str(" status[");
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

/// The floor workloads, the same in every binary: a control for the state of the machine.
pub fn floor_workloads(h: &Harness) {
    let config = FloorConfig { sink: None, bar_log: None, clock_log: None };
    h.create("floor", |title| Floor::open(black_box(&config), title));
    h.bench_batched("title-only", || String::from("main"), |title| title);
    let mut floor = Floor::open(&config, String::from("main"));
    h.bench("floor-resize", |i| {
        let (width, height) = size_of_round(i);
        black_box(&mut floor).resize(width, height)
    });
    h.bench("floor-render", |_| {
        black_box(black_box(&floor).render());
    });
    h.bench("floor-use", |i| {
        let (width, height) = size_of_round(i);
        floor.resize(width, height);
        black_box(floor.render());
    });
}

/// The size a use workload resizes to; it alternates so that the size changes.
#[inline(always)]
pub fn size_of_round(round: u32) -> (u32, u32) {
    (640 + (round & 1), black_box(480))
}

/// A cache line (and its neighbours) that nothing ever writes: the address MONITORX watches.
#[repr(align(256))]
struct Watched([u8; 256]);
static WATCHED: Watched = Watched([0; 256]);
pub static PARK_LOOPS: AtomicUsize = AtomicUsize::new(0);

/// Occupies the logical processor it runs on without using the core: MONITORX/MWAITX with a
/// timeout, forever. The OS sees a running thread; the core sees an idle sibling.
fn park_sibling() -> ! {
    use std::arch::asm;
    let address = &WATCHED.0[128] as *const u8 as usize;
    loop {
        PARK_LOOPS.fetch_add(1, Relaxed);
        unsafe {
            asm!(
                "mov {saved}, rbx",
                "monitorx",
                "mov ebx, {timeout:e}",
                "mov eax, 0",
                "mov ecx, 2",
                "mwaitx",
                "mov rbx, {saved}",
                saved = out(reg) _,
                timeout = in(reg) 0xF000_0000u32,
                inout("rax") address => _,
                inout("ecx") 0u32 => _,
                inout("edx") 0u32 => _,
                options(nostack, preserves_flags),
            );
        }
    }
}
