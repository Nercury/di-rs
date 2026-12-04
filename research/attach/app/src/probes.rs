//! The parts of the checks that end the process they run in. The app runs itself again as
//! `app --probe <name> ..` for each, so that a stack overflow shows as a failed child process.
//!
//! - `nest <inline|boxed> <bytes> <depth>`: creates nested `depth` deep, of parents of `bytes`
//!   bytes, on a thread with a 1 MiB stack (check r7).
//! - `bypass`: a constructor cycle that goes around its `Cx` (the evidence of check c8).
//! - `own <levels>`: `levels` scopes that own each other, built by a loop and then dropped, on a
//!   thread with a 1 MiB stack (check r7).

use std::cell::{Cell, OnceCell};
use std::hint::black_box;
use std::process::ExitCode;
use std::rc::{Rc, Weak};

use di::{Builder, Registry, Scope};

/// The stack of the thread the probes run on: what a main thread gets on Windows.
pub const STACK: usize = 1024 * 1024;

pub fn run(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["nest", form @ ("inline" | "boxed"), bytes, depth] => {
            let Ok(depth) = depth.parse::<u32>() else { return usage() };
            let boxed = form == "boxed";
            match bytes {
                "64" => on_thread(move || nest::<64>(boxed, depth)),
                "1024" => on_thread(move || nest::<1024>(boxed, depth)),
                "8192" => on_thread(move || nest::<8192>(boxed, depth)),
                _ => usage(),
            }
        }
        ["bypass"] => on_thread(bypass),
        ["own", levels] => {
            let Ok(levels) = levels.parse::<u32>() else { return usage() };
            on_thread(move || own(levels))
        }
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("usage: app --probe (nest (inline|boxed) (64|1024|8192) <depth> | bypass | own <levels>)");
    ExitCode::FAILURE
}

fn on_thread(probe: impl FnOnce() + Send + 'static) -> ExitCode {
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(probe).expect("the probe thread starts");
    if thread.join().is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

thread_local! {
    /// The lowest stack address a constructor of the nest probe saw.
    static DEEPEST: Cell<usize> = const { Cell::new(usize::MAX) };
}

/// A parent with `N` bytes of padding that knows how many more levels to nest.
struct Deep<const N: usize> {
    levels_below: u32,
    #[allow(dead_code)]
    pad: [u8; N],
}

/// A rough stack position: the address of a local of this call.
#[inline(never)]
fn stack_position() -> usize {
    let marker = 0u8;
    black_box(&raw const marker) as usize
}

fn note_stack() {
    DEEPEST.with(|deepest| deepest.set(deepest.get().min(stack_position())));
}

/// Nests `depth` creates inside the first one and prints one `NEST` line with the stack that
/// took. `boxed` chooses what the mod keeps as its child: the nested scope in a box of its own,
/// or the nested scope itself.
fn nest<const N: usize>(boxed: bool, depth: u32) {
    let mut builder = Builder::new();
    builder.max_depth(u32::MAX);
    if boxed {
        builder.attach(|cx, deep: &mut Deep<N>| {
            note_stack();
            (deep.levels_below > 0)
                .then(|| Box::new(cx.create(Deep::<N> { levels_below: deep.levels_below - 1, pad: [0; N] })))
        });
    } else {
        builder.attach(|cx, deep: &mut Deep<N>| {
            note_stack();
            (deep.levels_below > 0).then(|| cx.create(Deep::<N> { levels_below: deep.levels_below - 1, pad: [0; N] }))
        });
    }
    let registry = builder.build();
    let top = stack_position();
    let root = registry.cx().create(Deep::<N> { levels_below: depth, pad: [0; N] });
    let used = top - DEEPEST.get();

    let mut levels = 1;
    let mut scope = &root;
    loop {
        let below = match boxed {
            true => scope.child::<Option<Box<Scope<Deep<N>>>>>().and_then(|child| child.as_deref()),
            false => scope.child::<Option<Scope<Deep<N>>>>().and_then(|child| child.as_ref()),
        };
        let Some(below) = below else { break };
        levels += 1;
        scope = below;
    }
    assert_eq!(levels, depth + 1);
    // The deepest constructor ran inside `depth + 1` creates.
    println!(
        "NEST parent_bytes={} depth={depth} stack_used={used} per_level={}",
        size_of::<Deep<N>>(),
        used / (depth as usize + 1)
    );
    drop(root);
}

/// A parent whose mod creates the same parent type again, every time.
struct Loop;

/// A constructor cycle that does not pass on the `Cx` it gets: it reaches the registry through a
/// handle it captured and starts from `Registry::cx` again, at depth zero.
fn bypass() {
    let handle: Rc<OnceCell<Weak<Registry>>> = Rc::new(OnceCell::new());
    let mut builder = Builder::new();
    builder.attach({
        let handle = handle.clone();
        move |_cx, _: &mut Loop| {
            let registry = handle.get().and_then(Weak::upgrade).expect("the registry is set before the first create");
            Box::new(registry.cx().create(Loop))
        }
    });
    let registry = Rc::new(builder.build());
    let _ = handle.set(Rc::downgrade(&registry));
    let scope = registry.cx().create(Loop);
    println!("BYPASS returned a scope with {} children", scope.child_count());
}

/// A parent that carries the scope that was created before it, until its mod takes that over.
struct Stage {
    below: Option<Box<Scope<Stage>>>,
}

/// The child of a stage: owns the scope of the stage below.
struct Below(#[allow(dead_code)] Option<Box<Scope<Stage>>>);

/// Builds `levels` scopes that own each other, one create after the other, and drops the
/// outermost. No create runs inside another, so a depth limit of one level never fires. What is
/// as deep as `levels` is the ownership, and with it the recursion of the drop.
fn own(levels: u32) {
    let mut builder = Builder::new();
    builder.max_depth(1);
    builder.attach(|_, stage: &mut Stage| Below(stage.below.take()));
    let registry = builder.build();
    let cx = registry.cx();
    let mut top = cx.create(Stage { below: None });
    for _ in 1..levels {
        top = cx.create(Stage { below: Some(Box::new(top)) });
    }
    println!("OWN levels={levels} built");
    drop(top);
    println!("OWN levels={levels} dropped");
}
