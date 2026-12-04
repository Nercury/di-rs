//! The times of the section "Costs", roughly: the fastest of 7 runs of a million iterations
//! each, on whatever core the system gives. The docs ask to read their times as ratios, and so
//! does this. Run with `cargo run --release -p claims --bin timing`.

use std::hint::black_box;
use std::time::Instant;

use di::{Builder, Cx, Event, Scope};

struct Window {
    title: String,
    size: (u32, u32),
    dark: bool,
}

fn window() -> Window {
    Window {
        title: String::new(),
        size: (800, 600),
        dark: false,
    }
}

macro_rules! event {
    ($name:ident) => {
        enum $name {}
        impl Event for $name {
            type Parent = Window;
            type Args<'a> = u64;
        }
    };
}

event!(NoHooks);
event!(OneHook);
event!(ThreeHooks);

struct A(u64);
struct B(u64);
struct C(u64);

/// Nanoseconds per iteration: the fastest of 7 runs of a million.
fn fastest(mut run: impl FnMut()) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..7 {
        let start = Instant::now();
        for _ in 0..1_000_000 {
            run();
        }
        best = best.min(start.elapsed().as_nanos() as f64 / 1_000_000.0);
    }
    best
}

fn emits(cx: Cx<'_>, scope: &Scope<Window>) {
    let mut sum = 0u64;
    let none = fastest(|| cx.emit::<NoHooks>(black_box(scope), black_box(&mut sum)));
    let one = fastest(|| cx.emit::<OneHook>(black_box(scope), black_box(&mut sum)));
    let three = fastest(|| cx.emit::<ThreeHooks>(black_box(scope), black_box(&mut sum)));
    black_box(sum);
    println!(
        "docs: \"An event without hooks costs the lookup, which misses: 1 ns. With one hook 5.5 ns, with three 11.3 ns\""
    );
    println!(
        "    measured: no hooks {none:.1} ns, one hook {one:.1} ns, three hooks {three:.1} ns"
    );
    println!(
        "    as the docs split it: {:.1} ns per hook, {:.1} ns for an emit that has hooks",
        (three - one) / 2.0,
        one - (three - one) / 2.0
    );
}

fn main() {
    let mut builder = Builder::new();
    builder
        .attach(|_, _: &mut Window| A(1))
        .on::<OneHook>(|_, _, a, sum| *sum += a.0)
        .on::<ThreeHooks>(|_, _, a, sum| *sum += a.0);
    builder
        .attach(|_, _: &mut Window| B(2))
        .on::<ThreeHooks>(|_, _, b, sum| *sum += b.0);
    builder
        .attach(|_, _: &mut Window| C(3))
        .on::<ThreeHooks>(|_, _, c, sum| *sum += c.0);
    let registry = builder.build();
    let cx = registry.cx();
    let scope = cx.create(window());
    emits(cx, &scope);

    let first = fastest(|| {
        black_box(Scope::child::<A>(black_box(&scope)));
    });
    let second = fastest(|| {
        black_box(Scope::child::<B>(black_box(&scope)));
    });
    println!("docs: \"Scope::child: ... 1.2 ns for the first child, 2.2 ns for the second\"");
    println!("    measured: first {first:.1} ns, second {second:.1} ns");

    let bare = fastest(|| drop(black_box(window())));
    let empty = Builder::new().build();
    let miss = fastest(|| drop(black_box(empty.cx().create(black_box(window())))));
    let mut builder = Builder::new();
    builder.attach(|_, window: &mut Window| window.dark = true);
    let patched = builder.build();
    let patch = fastest(|| drop(black_box(patched.cx().create(black_box(window())))));
    let mut builder = Builder::new();
    builder.attach(|_, window: &mut Window| (window.size.0 as u64, window.dark as u64));
    let one_child = builder.build();
    let child = fastest(|| drop(black_box(one_child.cx().create(black_box(window())))));
    println!(
        "docs: \"On top of the 10 ns that moving and dropping a 48-byte window take, the miss costs 3 to 6 ns and a patch 5 to 9 ns\"; \"A window with one child of 16 bytes takes 37 to 39 ns to create and drop, the bare window 10 ns.\""
    );
    println!(
        "    measured: bare window {bare:.1} ns, create without mods {miss:.1} ns, with a patch \
         {patch:.1} ns, with one child of 16 bytes {child:.1} ns   (window is {} bytes, title {})",
        size_of::<Window>(),
        scope.title.len()
    );
}
