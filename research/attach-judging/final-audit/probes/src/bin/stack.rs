//! Nesting probes for the build in research/attach: the depth limit, the stack one nested create
//! takes, large parents, and the way around the guard.
//!
//! - `stack table`: for parents of 64 B, 1 KiB, 8 KiB and 64 KiB, the stack one more level of
//!   nesting takes (a mod of the parent creates the same parent type again; the mod keeps the
//!   nested scope inline or in a `Box`), and the deepest nest of 8 KiB parents a 1 MiB stack
//!   survives. Runs itself as `stack nest ..` once per measurement, because a nest that is too
//!   deep ends the process.
//! - `stack nest <inline|boxed> <bytes> <depth>`: one nest on a thread with a 1 MiB stack.
//! - `stack limit`: what `Builder::max_depth` does at its edges, and that emits count.
//! - `stack iterative-limit`: scopes nested by a loop instead of by nested creates, which the
//!   depth limit does not see, and how deep such a nest can be before its drop overflows a
//!   1 MiB stack (runs itself as `stack iterative <levels>`).
//! - `stack bypass`: a constructor cycle that starts again from `Registry::cx()`: ends in a stack
//!   overflow (the process dies).

#[path = "../../../../audit/common/probe_common.rs"]
mod pc;

use std::cell::{Cell, OnceCell};
use std::process::{Command, ExitCode};
use std::rc::{Rc, Weak};

use di::{Builder, Event, Registry, Scope};
use pc::*;

const C: &str = "attach";
const STACK: usize = 1024 * 1024;

thread_local! {
    static DEEPEST: Cell<usize> = const { Cell::new(usize::MAX) };
}

fn note_stack() {
    DEEPEST.with(|deepest| deepest.set(deepest.get().min(stack_mark())));
}

struct Deep<const N: usize> {
    levels_below: u32,
    #[allow(dead_code)]
    pad: [u8; N],
}

fn nest<const N: usize>(boxed: bool, depth: u32) {
    let mut b = Builder::new();
    b.max_depth(u32::MAX);
    if boxed {
        b.attach(|cx, deep: &mut Deep<N>| {
            note_stack();
            (deep.levels_below > 0)
                .then(|| Box::new(cx.create(Deep::<N> { levels_below: deep.levels_below - 1, pad: [0; N] })))
        });
    } else {
        b.attach(|cx, deep: &mut Deep<N>| {
            note_stack();
            (deep.levels_below > 0).then(|| cx.create(Deep::<N> { levels_below: deep.levels_below - 1, pad: [0; N] }))
        });
    }
    let r = b.build();
    let top = stack_mark();
    let root = r.cx().create(Deep::<N> { levels_below: depth, pad: [0; N] });
    let used = top - DEEPEST.get();
    let mut levels = 1u32;
    let mut scope = &root;
    loop {
        let below = if boxed {
            scope.child::<Option<Box<Scope<Deep<N>>>>>().and_then(|child| child.as_deref())
        } else {
            scope.child::<Option<Scope<Deep<N>>>>().and_then(|child| child.as_ref())
        };
        let Some(below) = below else { break };
        levels += 1;
        scope = below;
    }
    assert_eq!(levels, depth + 1);
    println!("NEST parent_bytes={} depth={depth} stack_used={used}", size_of::<Deep<N>>());
    drop(root);
    println!("NEST dropped");
}

fn on_thread(probe: impl FnOnce() + Send + 'static) -> ExitCode {
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(probe).expect("the probe thread starts");
    if thread.join().is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Runs `stack nest` in a child process: `(parent bytes, stack used)`, or `None` if it died.
fn run_nest(form: &str, bytes: usize, depth: u32) -> Option<(usize, usize)> {
    let program = std::env::current_exe().expect("the path of this program");
    let output = Command::new(program).args(["nest", form, &bytes.to_string(), &depth.to_string()]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().find(|line| line.starts_with("NEST parent_bytes="))?;
    let number = |name: &str| -> Option<usize> {
        line.split_whitespace().find_map(|field| field.strip_prefix(name)?.strip_prefix('=')?.parse().ok())
    };
    text.lines().any(|line| line == "NEST dropped").then_some(())?;
    Some((number("parent_bytes")?, number("stack_used")?))
}

fn table() {
    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
    for form in ["inline", "boxed"] {
        for bytes in [64usize, 1024, 8192, 65536] {
            // Per level: the difference between a nest of 6 and one of 3 (both fit 1 MiB for
            // every size here except 64 KiB unoptimized, which is reported as such).
            let (shallow, deep) = (run_nest(form, bytes, 2), run_nest(form, bytes, 5));
            match (shallow, deep) {
                (Some((parent, shallow)), Some((_, deep))) => {
                    let per_level = (deep - shallow) / 3;
                    println!(
                        "PROBE {C} stack {profile} {form} parent={parent} B: {per_level} B of stack per nested create ({:.2} times the parent)",
                        per_level as f64 / parent as f64
                    );
                }
                _ => println!("PROBE {C} stack {profile} {form} parent~{bytes} B: 6 nested creates do not fit a 1 MiB stack"),
            }
        }
        // The deepest nest of 8 KiB parents that survives, by bisection.
        let (mut works, mut dies) = (1u32, 512u32);
        if run_nest(form, 8192, dies).is_some() {
            println!("PROBE {C} stack {profile} {form} parent=8 KiB: 513 nested creates fit");
            continue;
        }
        while dies - works > 1 {
            let middle = works + (dies - works) / 2;
            if run_nest(form, 8192, middle).is_some() { works = middle } else { dies = middle }
        }
        println!(
            "PROBE {C} stack {profile} {form} parent=8 KiB on a 1 MiB stack: {} nested creates work, the next one overflows the stack (default max_depth is 64)",
            works + 1
        );
    }
}

// ------------------------------------------------------------------ the limit
struct Folder {
    depth: u32,
    #[allow(dead_code)]
    note: Noisy,
}

fn folders(limit: Option<u32>, log: &Log) -> Registry {
    let mut b = Builder::new();
    if let Some(limit) = limit {
        b.max_depth(limit);
    }
    b.attach({
        let log = log.clone();
        move |cx, folder: &mut Folder| {
            (folder.depth > 0).then(|| cx.create(Folder { depth: folder.depth - 1, note: Noisy::new("folder", &log) }))
        }
    });
    b.build()
}

/// A chain in which creates and emits alternate: a hook creates a scope whose constructor emits.
struct Ring {
    left: u32,
}
struct Bell;
enum Chime {}
impl Event for Chime {
    type Parent = Ring;
    type Args<'a> = u32;
}

fn limit() {
    let log = new_log();
    let before = live();
    // default limit 64: 64 creates inside each other work, the 65th panics
    let r = folders(None, &log);
    let fits = caught(|| r.cx().create(Folder { depth: 63, note: Noisy::new("folder", &log) }).child_count());
    let made_fit = take(&log).len();
    let too_deep = caught(|| r.cx().create(Folder { depth: 64, note: Noisy::new("folder", &log) }).child_count());
    let made_deep = take(&log).len();
    let message = too_deep.clone().err().unwrap_or_default();
    let ok = fits == Ok(1)
        && made_fit == 64
        && made_deep == 65
        && live() == before
        && message.starts_with("di: creating `stack::Folder` inside 64 nested creates");
    report(
        C,
        "limit-a default-64",
        if ok { "OK" } else { "DEFECT" },
        format!("a nest of 64 folders: {fits:?} ({made_fit} made and dropped); of 65: {made_deep} made and dropped, live {}, panic {message:?}", live() - before),
    );

    // the registry after the panic
    let again = caught(|| r.cx().create(Folder { depth: 10, note: Noisy::new("folder", &log) }).child_count());
    take(&log);
    report(C, "limit-b registry-usable-after-the-depth-panic", if again == Ok(1) { "OK" } else { "DEFECT" }, format!("{again:?}"));

    // max_depth(0): no type with mods can be created at all
    let zero = folders(Some(0), &log);
    let none = caught(|| zero.cx().create(Folder { depth: 0, note: Noisy::new("folder", &log) }).child_count());
    take(&log);
    report(
        C,
        "limit-c max_depth(0)",
        "NOTE",
        format!("with max_depth(0) the first create of a type that has mods panics, although nothing is nested: {none:?}"),
    );
    let one = folders(Some(1), &log);
    let flat = caught(|| one.cx().create(Folder { depth: 0, note: Noisy::new("folder", &log) }).child_count());
    let two = caught(|| one.cx().create(Folder { depth: 1, note: Noisy::new("folder", &log) }).child_count());
    take(&log);
    report(C, "limit-d max_depth(1)", "NOTE", format!("one create: {flat:?}; a create inside a create: {:?}", two.map_err(|m| m.chars().take(60).collect::<String>())));

    // creates and emits both count: how many scopes exist when the default limit is reached
    let rings = Rc::new(Cell::new(0u32));
    let mut b = Builder::new();
    b.attach({
        let rings = rings.clone();
        move |cx, ring: &mut Ring| {
            rings.set(rings.get() + 1);
            if ring.left > 0 {
                // a constructor that emits on a scope it creates: the hook creates the next ring
                let inner = cx.create(Tower { left: ring.left });
                let mut heard = 0;
                inner.emit::<Climb>(cx, &mut heard);
            }
            Bell
        }
    })
    .on::<Chime>(|_, _, _, heard| *heard += 1);
    b.attach(|_, _: &mut Tower| Bell).on::<Climb>(|cx, tower, _, heard| {
        *heard += 1;
        let ring = cx.create(Ring { left: tower.left - 1 });
        let mut chimes = 0;
        ring.emit::<Chime>(cx, &mut chimes);
    });
    let r = b.build();
    let deep_enough = caught(|| r.cx().create(Ring { left: 31 }).child_count());
    let made_31 = rings.replace(0);
    let too_much = caught(|| r.cx().create(Ring { left: 40 }).child_count());
    let made_40 = rings.replace(0);
    report(
        C,
        "limit-e emits-count-toward-max_depth",
        "NOTE",
        format!(
            "rings nested through a constructor that emits and a hook that creates: 32 rings {deep_enough:?} ({made_31} made); 41 rings: {made_40} made, then {:?}",
            too_much.err().unwrap_or_default().chars().take(110).collect::<String>()
        ),
    );
}

struct Tower {
    left: u32,
}
enum Climb {}
impl Event for Climb {
    type Parent = Tower;
    type Args<'a> = u32;
}

// ------------------------------------------------------------------ nesting without nested creates
/// A parent that carries the scope it wraps; its mod moves that scope into the child. A chain of
/// these is built by a loop, one create after the other, so no create is ever nested and the
/// depth limit never sees it. Dropping it goes through one scope per level.
struct Wrap {
    inner: Option<Box<Scope<Wrap>>>,
}

fn iterative(levels: u32) {
    let mut b = Builder::new();
    b.attach(|cx, wrap: &mut Wrap| {
        assert_eq!(cx.depth(), 1, "no create is nested in another");
        wrap.inner.take()
    });
    let r = b.build();
    let cx = r.cx();
    let mut scope = cx.create(Wrap { inner: None });
    for _ in 1..levels {
        scope = cx.create(Wrap { inner: Some(Box::new(scope)) });
    }
    println!("ITERATIVE built {levels} scopes inside each other with max_depth 64; dropping...");
    drop(scope);
    println!("ITERATIVE dropped");
}

/// The deepest chain of `iterative` whose drop a 1 MiB stack survives.
fn iterative_limit() {
    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
    let survives = |levels: u32| {
        let program = std::env::current_exe().expect("the path of this program");
        let output = Command::new(program).args(["iterative", &levels.to_string()]).output();
        output.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).lines().any(|line| line == "ITERATIVE dropped"))
    };
    let (mut works, mut dies) = (64u32, 1 << 20);
    if survives(dies) {
        println!("PROBE {C} iterative {profile}: {dies} levels drop on a 1 MiB stack");
        return;
    }
    while dies - works > 1 {
        let middle = works + (dies - works) / 2;
        if survives(middle) { works = middle } else { dies = middle }
    }
    println!(
        "PROBE {C} iterative {profile} NOTE: scopes nested by a loop (no nested create, so max_depth never fires): the drop of {works} levels fits a 1 MiB stack, of {dies} overflows it: about {} B of stack per level of nesting",
        STACK as u32 / works
    );
}

// ------------------------------------------------------------------ around the guard
struct Loop;

fn bypass() {
    let handle: Rc<OnceCell<Weak<Registry>>> = Rc::new(OnceCell::new());
    let mut b = Builder::new();
    b.attach({
        let handle = handle.clone();
        move |_cx, _: &mut Loop| {
            // A constructor that reaches the registry by another way than its Cx.
            let registry = handle.get().and_then(Weak::upgrade).expect("the registry");
            Box::new(registry.cx().create(Loop))
        }
    });
    let registry = Rc::new(b.build());
    let _ = handle.set(Rc::downgrade(&registry));
    println!("PROBE {C} bypass: a constructor cycle through Registry::cx() instead of the Cx it was given...");
    let result = caught(|| registry.cx().create(Loop).child_count());
    println!("PROBE {C} bypass RETURNED (guard held): {:?}", result.err());
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["table"] => {
            table();
            ExitCode::SUCCESS
        }
        ["nest", form @ ("inline" | "boxed"), bytes, depth] => {
            let depth: u32 = depth.parse().expect("a depth");
            let boxed = form == "boxed";
            match bytes {
                "64" => on_thread(move || nest::<64>(boxed, depth)),
                "1024" => on_thread(move || nest::<1024>(boxed, depth)),
                "8192" => on_thread(move || nest::<8192>(boxed, depth)),
                "65536" => on_thread(move || nest::<65536>(boxed, depth)),
                _ => panic!("sizes: 64, 1024, 8192, 65536"),
            }
        }
        ["limit"] => on_thread(limit),
        ["iterative", levels] => {
            let levels: u32 = levels.parse().expect("a number of levels");
            on_thread(move || iterative(levels))
        }
        ["iterative-limit"] => {
            iterative_limit();
            ExitCode::SUCCESS
        }
        ["bypass"] => on_thread(bypass),
        _ => {
            eprintln!(
                "usage: stack (table | nest (inline|boxed) (64|1024|8192|65536) <depth> | limit | iterative <levels> | iterative-limit | bypass)"
            );
            ExitCode::FAILURE
        }
    }
}
