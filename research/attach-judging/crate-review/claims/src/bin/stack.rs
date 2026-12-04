//! The stack statements of the crate docs, measured.
//!
//! `Builder::max_depth`: "every level of nested creates holds the parent by value ... one level
//! takes - in a release build about 2 times the size of the parent plus 0.5 KiB, - in an
//! unoptimized build up to 6 times the size of the parent plus 1.5 KiB. ... With parents of
//! 8 KiB that [1 MiB] stack overflows at 60 nested creates in a release build and at 20 in an
//! unoptimized one, before the limit is reached."
//!
//! Not checked, "How deep a scope owns": "Dropping the outermost one then recurses once per
//! level ...: on x86-64 Windows about 200 bytes of stack per level in a release build and 1 KiB
//! in an unoptimized one."
//!
//! Without arguments: measures the stack per level, by recording where the stack stands in the
//! constructor of each level, and then searches for the number of nested creates of 8 KiB
//! parents at which a 1 MiB stack overflows, by running itself as `stack overflow <levels>`
//! until that dies. Run it in both profiles: `cargo run -p claims --bin stack [--release]`.

use std::cell::RefCell;
use std::process::Command;

use di::{Builder, Scope};

thread_local! {
    static PLACES: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

#[inline(never)]
fn record() {
    let here = 0u8;
    let place = std::hint::black_box(&here) as *const u8 as usize;
    PLACES.with(|places| places.borrow_mut().push(place));
}

/// The distances between the places recorded one after the other: smallest and largest.
fn steps() -> (usize, usize, usize) {
    let places = PLACES.with(|places| std::mem::take(&mut *places.borrow_mut()));
    let steps: Vec<usize> = places
        .windows(2)
        .map(|pair| pair[0].abs_diff(pair[1]))
        .collect();
    (
        places.len(),
        steps.iter().min().copied().unwrap_or(0),
        steps.iter().max().copied().unwrap_or(0),
    )
}

struct Big<const N: usize> {
    left: u32,
    #[allow(dead_code)]
    bytes: [u8; N],
}

/// A mod that keeps the next level by value, in an `Option`.
fn by_value<const N: usize>(limit: Option<u32>) -> di::Registry {
    let mut builder = Builder::new();
    if let Some(limit) = limit {
        builder.max_depth(limit);
    }
    builder.attach(|cx, big: &mut Big<N>| {
        record();
        (big.left > 0).then(|| {
            cx.create(Big::<N> {
                left: big.left - 1,
                bytes: [0; N],
            })
        })
    });
    builder.build()
}

/// A mod that keeps the next level in a `Box`.
fn boxed<const N: usize>() -> di::Registry {
    let mut builder = Builder::new();
    builder.max_depth(u32::MAX);
    builder.attach(|cx, big: &mut Big<N>| {
        record();
        (big.left > 0).then(|| {
            Box::new(cx.create(Big::<N> {
                left: big.left - 1,
                bytes: [0; N],
            }))
        })
    });
    builder.build()
}

fn per_level<const N: usize>() {
    let registry = by_value::<N>(Some(u32::MAX));
    drop(registry.cx().create(Big::<N> {
        left: 20,
        bytes: [0; N],
    }));
    let (levels, low, high) = steps();
    let registry = boxed::<N>();
    drop(registry.cx().create(Big::<N> {
        left: 20,
        bytes: [0; N],
    }));
    let (_, boxed_low, boxed_high) = steps();
    println!(
        "  parent of {N:>5} bytes, {levels} levels: {low}..{high} bytes per level kept by value \
         ({:.2} x parent + {} over 2x), {boxed_low}..{boxed_high} kept in a Box",
        high as f64 / N as f64,
        high as i64 - 2 * N as i64,
    );
}

struct Probe;

impl Drop for Probe {
    fn drop(&mut self) {
        record();
    }
}

/// A parent that carries the scope created before it.
struct Layer {
    #[allow(dead_code)]
    inner: Option<Box<Scope<Layer>>>,
    #[allow(dead_code)]
    probe: Probe,
}

fn owning_depth(with_child: bool) {
    let mut builder = Builder::new();
    if with_child {
        builder.attach(|_, _: &mut Layer| 1u64);
    }
    let registry = builder.build();
    let cx = registry.cx();
    let mut scope = cx.create(Layer {
        inner: None,
        probe: Probe,
    });
    for _ in 0..200 {
        scope = cx.create(Layer {
            inner: Some(Box::new(scope)),
            probe: Probe,
        });
    }
    drop(scope);
    let (levels, low, high) = steps();
    println!(
        "  {levels} scopes inside each other, {}: dropping takes {low}..{high} bytes per level",
        if with_child {
            "each with a child"
        } else {
            "no children"
        }
    );
}

/// A parent that hands the scope created before it to a mod, which keeps it as its child: the
/// scopes own each other through the chain of children instead of through the parent.
struct Carrier {
    hand_over: Option<Box<Scope<Carrier>>>,
}

struct Carried {
    #[allow(dead_code)]
    inner: Option<Box<Scope<Carrier>>>,
    #[allow(dead_code)]
    probe: Probe,
}

fn owning_depth_through_children() {
    let mut builder = Builder::new();
    builder.attach(|_, carrier: &mut Carrier| Carried {
        inner: carrier.hand_over.take(),
        probe: Probe,
    });
    let registry = builder.build();
    let cx = registry.cx();
    let mut scope = cx.create(Carrier { hand_over: None });
    for _ in 0..200 {
        scope = cx.create(Carrier {
            hand_over: Some(Box::new(scope)),
        });
    }
    drop(scope);
    let (levels, low, high) = steps();
    println!(
        "  {levels} scopes inside each other, each kept by a child of the next: dropping takes \
         {low}..{high} bytes per level"
    );
}

/// Nests `levels` creates of 8 KiB parents on a thread with a stack of 1 MiB, default limit.
fn overflow(levels: u32) {
    let work = move || {
        let registry = by_value::<8192>(None);
        let scope = registry.cx().create(Big::<8192> {
            left: levels - 1,
            bytes: [0; 8192],
        });
        std::hint::black_box(&scope);
    };
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(work)
        .expect("the thread starts")
        .join()
        .expect("no panic");
    println!("survived {levels}");
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.get(1).map(String::as_str) == Some("overflow") {
        overflow(arguments[2].parse().expect("a number of levels"));
        return;
    }

    let profile = if cfg!(debug_assertions) {
        "unoptimized"
    } else {
        "release"
    };
    // Measured on a thread with room for every level, whatever a level takes.
    let measure = move || {
        println!("{profile} build: stack per level of nested creates");
        per_level::<64>();
        per_level::<1024>();
        per_level::<2560>();
        per_level::<8192>();

        println!("{profile} build: stack per level of scopes that own each other");
        owning_depth(false);
        owning_depth(true);
        owning_depth_through_children();
    };
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(measure)
        .expect("the thread starts")
        .join()
        .expect("the measurement ran");

    println!("{profile} build: nested creates of 8 KiB parents on a stack of 1 MiB, limit 64");
    let myself = std::env::current_exe().expect("the path of this program");
    let mut first_dead = None;
    for levels in 1..=64u32 {
        let output = Command::new(&myself)
            .args(["overflow", &levels.to_string()])
            .output()
            .expect("the program starts");
        if !output.status.success() {
            first_dead = Some((levels, output.status));
            break;
        }
    }
    match first_dead {
        Some((levels, status)) => println!(
            "  {} nested creates fit, the stack overflows at {levels} ({status})",
            levels - 1
        ),
        None => println!("  64 nested creates fit: the limit is reached before the stack ends"),
    }
}
