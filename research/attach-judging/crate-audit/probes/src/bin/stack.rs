//! Nesting probes for the `di` crate at the repository root: the depth limit, the stack one
//! nested create takes, large parents, and the ways around the guard. A port of
//! `../final-audit/probes/src/bin/stack.rs`; what a registered closure captures is `Send + Sync`
//! here.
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
//! - `stack bypass-threads <levels>`: the same cycle with every level on a thread of its own,
//!   which a shared registry makes possible: `levels` creates inside each other, far beyond the
//!   limit, and no stack to run out of.

use std::cell::Cell;
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, OnceLock, Weak};

use di::{Builder, Event, Registry, Scope};
use probes::*;

const C: &str = "crate";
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
            Scope::child::<Option<Box<Scope<Deep<N>>>>>(&scope).and_then(|child| child.as_deref())
        } else {
            Scope::child::<Option<Scope<Deep<N>>>>(&scope).and_then(|child| child.as_ref())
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
                _ => println!(
                    "PROBE {C} stack {profile} {form} parent~{bytes} B: 6 nested creates do not fit a 1 MiB stack"
                ),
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
    let fits = caught(|| Scope::child_count(&r.cx().create(Folder { depth: 63, note: Noisy::new("folder", &log) })));
    let made_fit = take(&log).len();
    let too_deep =
        caught(|| Scope::child_count(&r.cx().create(Folder { depth: 64, note: Noisy::new("folder", &log) })));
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
        format!(
            "a nest of 64 folders: {fits:?} ({made_fit} made and dropped); of 65: {made_deep} made and dropped, live {}, panic {message:?}",
            live() - before
        ),
    );

    // the registry after the panic
    let again = caught(|| Scope::child_count(&r.cx().create(Folder { depth: 10, note: Noisy::new("folder", &log) })));
    take(&log);
    report(
        C,
        "limit-b registry-usable-after-the-depth-panic",
        if again == Ok(1) { "OK" } else { "DEFECT" },
        format!("{again:?}"),
    );

    // max_depth(0) is rejected where it is set (the original probe, written before the fix round
    // of research/attach, ended here with that panic uncaught)
    let zero = caught(|| folders(Some(0), &log)).err().unwrap_or_default();
    report(
        C,
        "limit-c max_depth(0)",
        if zero.starts_with("di: Builder::max_depth(0) would make every create") { "OK" } else { "DEFECT" },
        format!("rejected when it is set: {zero:?}"),
    );
    let one = folders(Some(1), &log);
    let flat = caught(|| Scope::child_count(&one.cx().create(Folder { depth: 0, note: Noisy::new("folder", &log) })));
    let two = caught(|| Scope::child_count(&one.cx().create(Folder { depth: 1, note: Noisy::new("folder", &log) })));
    take(&log);
    report(
        C,
        "limit-d max_depth(1)",
        "NOTE",
        format!(
            "one create: {flat:?}; a create inside a create: {:?}",
            two.map_err(|m| m.chars().take(60).collect::<String>())
        ),
    );

    // creates and emits both count: how many scopes exist when the default limit is reached
    let rings = Arc::new(AtomicU32::new(0));
    let mut b = Builder::new();
    b.attach({
        let rings = rings.clone();
        move |cx, ring: &mut Ring| {
            rings.fetch_add(1, Relaxed);
            if ring.left > 0 {
                // a constructor that emits on a scope it creates: the hook creates the next ring
                let inner = cx.create(Tower { left: ring.left });
                let mut heard = 0;
                cx.emit::<Climb>(&inner, &mut heard);
            }
            Bell
        }
    })
    .on::<Chime>(|_, _, _, heard| *heard += 1);
    b.attach(|_, _: &mut Tower| Bell).on::<Climb>(|cx, tower, _, heard| {
        *heard += 1;
        let ring = cx.create(Ring { left: tower.left - 1 });
        let mut chimes = 0;
        cx.emit::<Chime>(&ring, &mut chimes);
    });
    let r = b.build();
    let deep_enough = caught(|| Scope::child_count(&r.cx().create(Ring { left: 31 })));
    let made_31 = rings.swap(0, Relaxed);
    let too_much = caught(|| Scope::child_count(&r.cx().create(Ring { left: 40 })));
    let made_40 = rings.swap(0, Relaxed);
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
        output
            .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).lines().any(|line| line == "ITERATIVE dropped"))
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
    let handle: Arc<OnceLock<Weak<Registry>>> = Arc::new(OnceLock::new());
    let mut b = Builder::new();
    b.attach({
        let handle = handle.clone();
        move |_cx, _: &mut Loop| {
            // A constructor that reaches the registry by another way than its Cx.
            let registry = handle.get().and_then(Weak::upgrade).expect("the registry");
            Box::new(registry.cx().create(Loop))
        }
    });
    let registry = Arc::new(b.build());
    let _ = handle.set(Arc::downgrade(&registry));
    println!("PROBE {C} bypass: a constructor cycle through Registry::cx() instead of the Cx it was given...");
    let result = caught(|| Scope::child_count(&registry.cx().create(Loop)));
    println!("PROBE {C} bypass RETURNED (guard held): {:?}", result.err());
}

/// The cycle of `bypass`, one thread per level. Every level starts from `Registry::cx()`, so
/// every constructor sees depth 1 and the limit never fires; a thread has a stack of its own, so
/// nothing overflows either. It ends here because the parent counts down.
struct Relay {
    left: u32,
}

fn bypass_threads(levels: u32) {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    static DEEPEST_SEEN: AtomicU32 = AtomicU32::new(0);
    static ALIVE_AT_ONCE: AtomicU32 = AtomicU32::new(0);
    let registry = REGISTRY.get_or_init(|| {
        let mut b = Builder::new();
        b.max_depth(4);
        b.attach(|cx, relay: &mut Relay| {
            DEEPEST_SEEN.fetch_max(cx.depth(), Relaxed);
            ALIVE_AT_ONCE.fetch_add(1, Relaxed);
            let left = relay.left;
            if left == 0 {
                return 0;
            }
            // The scope cannot leave the thread that creates it; what it counted can.
            let below = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
                let registry = REGISTRY.get().expect("the registry");
                let scope = registry.cx().create(Relay { left: left - 1 });
                1 + *Scope::child::<u32>(&scope).expect("the count")
            });
            below.expect("the thread starts").join().expect("the level below finished")
        });
        b.build()
    });
    let scope = registry.cx().create(Relay { left: levels });
    let below = *Scope::child::<u32>(&scope).expect("the count");
    println!(
        "PROBE {C} bypass-threads NOTE: max_depth is 4; a constructor that starts a thread which creates again from Registry::cx() nested {} creates inside each other, {} of them alive at once, and every constructor saw depth {}",
        below + 1,
        ALIVE_AT_ONCE.load(Relaxed),
        DEEPEST_SEEN.load(Relaxed)
    );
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
        ["bypass-threads", levels] => {
            let levels: u32 = levels.parse().expect("a number of levels");
            on_thread(move || bypass_threads(levels))
        }
        _ => {
            eprintln!(
                "usage: stack (table | nest (inline|boxed) (64|1024|8192|65536) <depth> | limit | iterative <levels> | iterative-limit | bypass | bypass-threads <levels>)"
            );
            ExitCode::FAILURE
        }
    }
}
