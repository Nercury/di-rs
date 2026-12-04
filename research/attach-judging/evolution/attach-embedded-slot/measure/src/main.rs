//! Measurements of the embedded-slot build: allocations, bytes and time of creating one window
//! with its mods and dropping it, against the same behaviour written by hand (`plain`).
//!
//! Run: `cargo +stable run --release -p measure` (one to two minutes on a free machine).
//!
//! What is inside the measured region. `open_window` makes the `Window` value itself, so the
//! window cannot be built outside the region. Its title can: the title `String` is allocated
//! before the region, moved into the window, and taken back out before the window is dropped.
//! The region therefore holds the window's field initialisation, the registry lookup, the mods'
//! constructors and the drop of the mods, and no allocation that a window without mods makes.
//! Nothing is subtracted. `plain` is measured the same way, and `floor` is the same round on a
//! bare window struct, which is what the harness itself costs.
//!
//! Allocations are counted in one round with the counting allocator switched on. Time is
//! measured with it switched off, each set of seven runs in a child process of its own whose
//! heap is primed first; `timing` says why. Without arguments this program is the parent;
//! `--set NAME` and `--variant NAME` are the children. Progress goes to stderr, one line per set.
//!
//! `RESULT` lines have the shapes every candidate build prints. `DETAIL` and `VARIANT` lines are
//! this build's own: the sets behind each result, the same workloads in a process older than 3
//! seconds (`after-3s`), and the mechanisms that were compared (`variants`). The process exits
//! with 1 if an allocation count or a rendered line that the checks rely on is not what the
//! design claims.

#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod counting;
mod timing;
mod variants;

use std::hint::black_box;
use std::mem::size_of;
use std::process::ExitCode;
use std::time::Instant;

use counting::Counts;
use di::{Registry, Slot};
use editor_core::probe::DropNote;
use editor_core::{DEFAULT_SIZE, Theme, Window, WindowMod, open_window};
use plain::Editor;
use timing::{Bench, ChildOptions, Workload};

#[global_allocator]
static ALLOCATOR: counting::Counting = counting::Counting;

/// Interleaved passes over the scenario workloads, over the variants, and in old processes.
const PASSES: usize = 5;
const VARIANT_PASSES: usize = 3;
const SLOW_PHASE_PASSES: usize = 2;

const VARIANTS: [&str; 5] = ["m0", "m1", "m2", "m3", "m4"];

/// The registry of a measured variant.
fn registry(variant: &str) -> Registry {
    let mut registry = Registry::new();
    match variant {
        // No mod of Window. The registry is not empty: it holds a mod of another parent type.
        "m0" => mod_clock::register(&mut registry, None),
        "m1" => mod_theme::register(&mut registry),
        "m2" => mod_logger::register(&mut registry, None),
        "m3" => {
            mod_statusbar::register(&mut registry, None);
            mod_clock::register(&mut registry, None);
        }
        "m4" => {
            mod_theme::register(&mut registry);
            mod_logger::register(&mut registry, None);
            mod_statusbar::register(&mut registry, None);
            mod_clock::register(&mut registry, None);
        }
        other => panic!("no variant named {other}"),
    }
    registry
}

/// Opens a window and drops it, handing the title back so that the next round reuses it.
fn di_round(registry: &Registry, title: String) -> String {
    let mut window = open_window(black_box(registry), black_box(title));
    black_box(&mut window);
    std::mem::take(&mut window.title)
}

fn plain_round(title: String) -> String {
    let mut editor = Editor::open(black_box(title), None);
    black_box(&mut editor);
    std::mem::take(&mut editor.window_mut().title)
}

/// The same round on a window struct that has no slot and no registry: the harness alone.
fn floor_round(title: String) -> String {
    let mut window =
        plain::Window { title: black_box(title), size: DEFAULT_SIZE, theme: Theme::Light, dropped: DropNote::none() };
    black_box(&mut window);
    std::mem::take(&mut window.title)
}

/// Runs `iterations` rounds on one title.
fn rounds(iterations: u32, mut round: impl FnMut(String) -> String) {
    let mut title = String::from("main");
    for _ in 0..iterations {
        title = round(title);
    }
}

/// The allocator activity of one round.
fn count_round(round: impl FnOnce(String) -> String) -> Counts {
    let title = String::from("main");
    let (title, counts) = counting::count(|| round(title));
    drop(title);
    counts
}

/// The size a round of a use workload resizes to; it alternates so that the size changes.
fn size(round: u32) -> (u32, u32) {
    (black_box(640 + (round & 1)), black_box(480))
}

/// The timed workloads of the scenario, by name.
fn workloads() -> Vec<Workload> {
    let mut all = vec![
        // One small allocation and its free: the unit most of the other numbers are made of.
        Workload::new("alloc-pair", |timer| {
            timer.time(|iterations| {
                for round in 0..u64::from(iterations) {
                    black_box(Box::new(black_box([round; 3])));
                }
            })
        }),
        Workload::new("floor", |timer| timer.time(|iterations| rounds(iterations, floor_round))),
    ];
    for variant in VARIANTS {
        all.push(Workload::new(variant, move |timer| {
            let registry = registry(variant);
            timer.time(|iterations| rounds(iterations, |title| di_round(&registry, title)));
        }));
    }
    all.push(Workload::new("plain", |timer| timer.time(|iterations| rounds(iterations, plain_round))));

    // One resize and one render on a window that already exists; then each alone.
    all.push(Workload::new("use plain", |timer| {
        let mut editor = Editor::open("main", None);
        timer.time(|iterations| {
            for round in 0..iterations {
                let (width, height) = size(round);
                editor.resize(width, height);
                black_box(editor.render());
            }
        });
    }));
    all.push(Workload::new("use di", |timer| {
        let registry = registry("m4");
        let mut window = open_window(&registry, "main");
        timer.time(|iterations| {
            for round in 0..iterations {
                let (width, height) = size(round);
                window.resize(width, height);
                black_box(window.render());
            }
        });
    }));
    all.push(Workload::new("resize plain", |timer| {
        let mut editor = Editor::open("main", None);
        timer.time(|iterations| {
            for round in 0..iterations {
                let (width, height) = size(round);
                black_box(&mut editor).resize(width, height);
            }
        });
    }));
    all.push(Workload::new("resize di", |timer| {
        let registry = registry("m4");
        let mut window = open_window(&registry, "main");
        timer.time(|iterations| {
            for round in 0..iterations {
                let (width, height) = size(round);
                black_box(&mut window).resize(width, height);
            }
        });
    }));
    all.push(Workload::new("render plain", |timer| {
        let editor = Editor::open("main", None);
        timer.time(|iterations| {
            for _ in 0..iterations {
                black_box(black_box(&editor).render());
            }
        });
    }));
    all.push(Workload::new("render di", |timer| {
        let registry = registry("m4");
        let window = open_window(&registry, "main");
        timer.time(|iterations| {
            for _ in 0..iterations {
                black_box(black_box(&window).render());
            }
        });
    }));
    all
}

fn names(workloads: Vec<Workload>) -> Vec<String> {
    workloads.into_iter().map(|workload| workload.name).collect()
}

fn child(born: Instant, workloads: Vec<Workload>, name: &str, options: &[&str]) -> ExitCode {
    let workload = workloads.into_iter().find(|workload| workload.name == name);
    match (workload, ChildOptions::parse(options)) {
        (Some(workload), Some(options)) => {
            timing::run_child(born, workload, options);
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("usage: measure [(--set | --variant) NAME [--slow-phase] [--full-speed NS] [--priming BLOCKS]]");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let born = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match &args[..] {
        [] => parent(),
        ["--set", name, options @ ..] => child(born, workloads(), name, options),
        ["--variant", name, options @ ..] => child(born, variants::workloads(), name, options),
        _ => usage(),
    }
}

fn parent() -> ExitCode {
    let mut problems = Vec::new();

    // The hand-written floor has to behave like the m4 window before it is compared with it.
    {
        let registry = registry("m4");
        let mut window = open_window(&registry, "main");
        let mut editor = Editor::open("main", None);
        let mut renders = vec![(window.render(), editor.render())];
        for (width, height) in [(1024, 768), (640, 480)] {
            window.resize(width, height);
            editor.resize(width, height);
            renders.push((window.render(), editor.render()));
        }
        for (di, plain) in &renders {
            println!("DETAIL render di=\"{di}\" plain=\"{plain}\"");
            if di != plain {
                problems.push(format!("plain renders \"{plain}\" where the m4 window renders \"{di}\""));
            }
        }
    }

    let (m4, registration) = counting::count(|| registry("m4"));
    drop(m4);
    let mut counts: Vec<(&str, Counts)> = VARIANTS
        .iter()
        .map(|&variant| {
            let registry = registry(variant);
            (variant, count_round(|title| di_round(&registry, title)))
        })
        .collect();
    counts.push(("plain", count_round(plain_round)));

    let mut bench = Bench::new(&["--set"], names(workloads()));
    bench.run(PASSES);
    let mut variants = Bench::new(&["--variant"], names(variants::workloads()));
    variants.run(VARIANT_PASSES);
    let slow_names = ["floor", "m4", "plain"];
    let mut slow = Bench::new(&["--set"], slow_names.map(String::from)).in_slow_phase();
    slow.run(SLOW_PHASE_PASSES);

    println!(
        "DETAIL machine calibration={:.0} at full speed (ns per 1000 dependent multiply-add steps)",
        bench.full_speed()
    );
    println!("DETAIL alloc-pair ns: {}", bench.detail("alloc-pair"));
    println!("DETAIL floor ns: {}", bench.detail("floor"));
    for &(name, Counts { allocs, reallocs, frees, bytes }) in &counts {
        println!(
            "DETAIL {name} allocs={allocs} reallocs={reallocs} frees={frees} bytes={bytes} ns: {}",
            bench.detail(name)
        );
        if frees != allocs {
            problems.push(format!("{name}: {allocs} allocations but {frees} frees in one create and drop"));
        }
        if matches!(name, "m0" | "m1") && allocs + reallocs != 0 {
            problems.push(format!("{name} allocated; a window without a mod value must not allocate"));
        }
    }
    for name in ["use plain", "use di", "resize plain", "resize di", "render plain", "render di"] {
        println!("DETAIL {name} ns: {}", bench.detail(name));
    }
    for name in slow_names {
        let set = slow.kept(name).0;
        println!(
            "DETAIL after-3s {name} ns={:.1} with calibration={:.0}/{:.0} ({:.2}x the full-speed calibration)",
            set.best,
            set.calibration.0,
            set.calibration.1,
            set.calibration.0.min(set.calibration.1) / bench.full_speed(),
        );
    }
    for (bench, phase) in [(&bench, "scenario"), (&variants, "variant")] {
        for name in bench.unsettled() {
            println!("DETAIL unsettled {phase} {name}: no set counted; its fastest set is reported");
        }
    }
    println!(
        "DETAIL size slot_bytes={} window_bytes={} plain_window_bytes={} plain_editor_bytes={} registry_bytes={}",
        size_of::<Slot<dyn WindowMod>>(),
        size_of::<Window>(),
        size_of::<plain::Window>(),
        size_of::<Editor>(),
        size_of::<Registry>(),
    );
    println!(
        "DETAIL registration allocs={} reallocs={} bytes={}",
        registration.allocs, registration.reallocs, registration.bytes
    );

    variants::report(&variants);

    for (name, counts) in &counts {
        println!("RESULT {name} allocs={} bytes={} ns={:.1}", counts.events(), counts.bytes, bench.ns(name));
    }
    // The handle is the window: there is no wrapper type.
    println!("RESULT size handle_bytes={} window_bytes={}", size_of::<Window>(), size_of::<Window>());
    println!("RESULT registration allocs={} bytes={}", registration.events(), registration.bytes);
    println!("RESULT use plain_ns={:.1} di_ns={:.1}", bench.ns("use plain"), bench.ns("use di"));

    for problem in &problems {
        println!("PROBLEM {problem}");
    }
    if problems.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
