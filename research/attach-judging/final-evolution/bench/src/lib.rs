//! The loops the evolution timings share, written once and instantiated against the unchanged di
//! and against each patched copy, plus what it takes to time them on this machine.
//!
//! Where a thread runs decides more than anything measured here: the machine these probes were
//! made on has four fast and eight compact cores with two logical processors each, and Windows
//! moves a busy thread between them. [`pin`] therefore times one multiplication chain on every
//! logical processor and starts the program again, pinned (`cmd /c start /affinity`, the way the
//! build's own `measure::launch` does it).

use std::hint::black_box;
use std::process::{Command, Stdio};
use std::sync::Barrier;
use std::time::Instant;

/// A parent with one child of 8 bytes (one allocation of 24), one exclusive and one shared hook:
/// the smallest thing that goes through every path of di. `$builder` makes the builder, so that
/// a copy with a mode parameter can be measured in each of its modes.
macro_rules! job {
    ($name:ident, $di:ident, $registry:ty, $builder:expr) => {
        pub mod $name {
            use std::hint::black_box;

            #[allow(unused_imports)]
            use $di::*;

            pub struct Job(pub u64);
            pub struct Tag(pub u64);

            pub enum Tick {}
            impl EventMut for Tick {
                type Parent = Job;
                type Args<'a> = u64;
            }

            pub enum Peek {}
            impl Event for Peek {
                type Parent = Job;
                type Args<'a> = u64;
            }

            pub type Shared = $registry;

            pub fn registry() -> Shared {
                let mut builder = $builder;
                builder
                    .attach(|_, job: &mut Job| Tag(job.0))
                    .on_mut::<Tick>(|_, job, tag, by| {
                        job.0 += *by;
                        tag.0 += 1;
                    })
                    .on::<Peek>(|_, job, tag, sum| *sum += job.0 + tag.0);
                builder.build()
            }

            pub fn create_drop(registry: &Shared, iterations: u32) -> u64 {
                let cx = registry.cx();
                let mut sum = 0;
                for n in 0..iterations {
                    let scope = cx.create(black_box(Job(u64::from(n))));
                    sum += black_box(&scope).0;
                    drop(scope);
                }
                sum
            }

            /// One exclusive and one shared emit, each with one hook that has a child.
            pub fn emit(registry: &Shared, iterations: u32) -> u64 {
                let cx = registry.cx();
                let mut scope = cx.create(Job(0));
                let mut sum = 0;
                for _ in 0..iterations {
                    black_box(&mut scope).emit_mut::<Tick>(cx, black_box(&mut 1));
                    black_box(&scope).emit::<Peek>(cx, &mut sum);
                }
                sum
            }
        }
    };
}

pub mod job {
    job!(step1, di, Registry, Builder::new());
    job!(islands, di_islands, Registry, Builder::new());
    job!(sendable, di_sendable, Registry, Builder::new());
    job!(modes_local, di_modes, Registry, Builder::new());
    job!(modes_islands, di_modes, Registry<Islands>, Builder::<Islands>::in_mode());
    job!(modes_sendable, di_modes, Registry<Sendable>, Builder::<Sendable>::in_mode());
    job!(fallible, di_fallible, Registry, Builder::new());
    job!(keys, di_keys, Registry, Builder::new());
}

/// The editor scenario of research/attach with all four mods and no sink (the build's row m4,
/// here including the allocation of the window's title): create+drop, and resize + render.
/// `$open` turns what the base crate's `open_window` returns into the scope.
macro_rules! scenario {
    ($name:ident, $di:ident, $core:ident, $theme:ident, $logger:ident, $statusbar:ident, $clock:ident) => {
        scenario!($name, $di, $core, $theme, $logger, $statusbar, $clock, std::convert::identity);
    };
    ($name:ident, $di:ident, $core:ident, $theme:ident, $logger:ident, $statusbar:ident, $clock:ident, $open:path) => {
        pub mod $name {
            use std::hint::black_box;

            use $core::WindowOps;

            fn open_window(cx: $di::Cx<'_>, title: &str) -> $di::Scope<$core::Window> {
                $open($core::open_window(cx, title))
            }

            pub type Shared = $di::Registry;

            pub fn registry() -> Shared {
                let mut builder = $di::Builder::new();
                $theme::register(&mut builder);
                $logger::register(&mut builder, None);
                $statusbar::register(&mut builder, None);
                $clock::register(&mut builder, None);
                builder.build()
            }

            pub fn create_drop(registry: &Shared, iterations: u32) -> u64 {
                let cx = registry.cx();
                let mut sum = 0;
                for _ in 0..iterations {
                    let window = open_window(cx, black_box("main"));
                    sum += u64::from(black_box(&window).size.0);
                    drop(window);
                }
                sum
            }

            pub fn resize_render(registry: &Shared, iterations: u32) -> u64 {
                let cx = registry.cx();
                let mut window = open_window(cx, "main");
                let mut out = String::with_capacity(128);
                let mut sum = 0;
                for n in 0..iterations {
                    black_box(&mut window).resize(cx, 640 + (n & 1), 480);
                    out.clear();
                    black_box(&window).render_into(cx, &mut out);
                    sum += out.len() as u64;
                }
                sum
            }
        }
    };
}

pub mod scenario {
    scenario!(step1, di, editor_core, mod_theme, mod_logger, mod_statusbar, mod_clock);
    scenario!(
        islands,
        di_islands,
        editor_core_islands,
        mod_theme_islands,
        mod_logger_islands,
        mod_statusbar_islands,
        mod_clock_islands
    );
    scenario!(
        modes_local,
        di_modes,
        editor_core_modes,
        mod_theme_modes,
        mod_logger_modes,
        mod_statusbar_modes,
        mod_clock_modes
    );
    scenario!(
        fallible,
        di_fallible,
        editor_core_fallible,
        mod_theme_fallible,
        mod_logger_fallible,
        mod_statusbar_fallible,
        mod_clock_fallible
    );
    scenario!(keys, di_keys, editor_core_keys, mod_theme_keys, mod_logger_keys, mod_statusbar_keys, mod_clock_keys);

    /// With `!` as the error, the `Result` of the trait crates' `open_window` holds a scope.
    pub fn infallible<T>(result: Result<T, !>) -> T {
        let Ok(value) = result;
        value
    }

    // The scenario written against the registration and context traits, in an app without errors.
    scenario!(
        traits,
        di_fallible,
        editor_core_trait,
        mod_theme_trait,
        mod_logger_trait,
        mod_statusbar_trait,
        mod_clock_trait,
        super::infallible
    );
}

/// One allocation of the job's node size and its free.
pub fn alloc_only(iterations: u32) -> u64 {
    let mut sum = 0;
    for n in 0..iterations {
        let node = black_box(Box::new((0usize, 0usize, u64::from(n))));
        sum += node.2;
        drop(node);
    }
    sum
}

/// Runs `work` on `threads` threads at once, started together; returns the nanoseconds per
/// iteration of each thread, fastest first.
pub fn timed(threads: usize, iterations: u32, work: impl Fn(u32) -> u64 + Sync) -> Vec<f64> {
    let barrier = Barrier::new(threads);
    let mut times: Vec<f64> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    let start = Instant::now();
                    black_box(work(black_box(iterations)));
                    start.elapsed().as_nanos() as f64 / f64::from(iterations)
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().expect("the worker finished")).collect()
    });
    times.sort_by(f64::total_cmp);
    times
}

pub mod pin {
    use super::*;

    /// One step of a chain of multiplications that depend on each other, in nanoseconds. The
    /// multiplier passes through `black_box`, so the chain cannot be folded.
    pub fn multiplication_step() -> f64 {
        let steps = 20_000_000u32;
        let mut best = f64::MAX;
        for _ in 0..3 {
            let start = Instant::now();
            let mut x = 1u64;
            for _ in 0..steps {
                x = x.wrapping_mul(black_box(6364136223846793005)).wrapping_add(1442695040888963407);
            }
            black_box(x);
            best = best.min(start.elapsed().as_nanos() as f64 / f64::from(steps));
        }
        best
    }

    /// The program itself through `cmd /c start`, with `options` for `start`.
    pub fn again(options: &[&str]) -> Command {
        let program = std::env::current_exe().expect("the path of this program");
        let mut command = Command::new("cmd.exe");
        // `start` takes its first quoted argument as a window title, hence the empty one.
        command.args(["/c", "start", "", "/b", "/wait"]).args(options).arg(program);
        command.stdin(Stdio::null());
        command
    }

    /// The logical processors of this machine in two groups: those within 15% of the fastest
    /// multiplication step, and the rest. Call with `--calibrate` handled by [`calibrate_if_asked`].
    pub fn processors() -> (Vec<usize>, Vec<usize>, f64) {
        let count = std::thread::available_parallelism().map_or(1, |count| count.get()).min(64);
        let steps: Vec<f64> = (0..count)
            .map(|processor| {
                let mask = format!("{:X}", 1u64 << processor);
                let output = again(&["/affinity", &mask]).arg("--calibrate").output().expect("cmd starts");
                String::from_utf8_lossy(&output.stdout).trim().parse::<f64>().expect("a calibration")
            })
            .collect();
        let fastest = steps.iter().copied().fold(f64::MAX, f64::min);
        let (fast, slower) = (0..count).partition(|&processor| steps[processor] <= fastest * 1.15);
        (fast, slower, fastest)
    }

    /// Answers the `--calibrate` argument [`processors`] starts the program with.
    pub fn calibrate_if_asked() {
        if std::env::args().nth(1).as_deref() == Some("--calibrate") {
            println!("{}", multiplication_step());
            std::process::exit(0);
        }
    }

    pub fn mask(processors: &[usize]) -> String {
        format!("{:X}", processors.iter().fold(0u64, |mask, processor| mask | 1 << processor))
    }
}
