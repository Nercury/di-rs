//! Break-it probes for attach-embedded-slot.

#[path = "../../../common/probe_common.rs"]
mod pc;

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use di::{Host, Registry, Slot};
use editor_core::{Theme, Window, open_window};
use pc::*;

const C: &str = "embedded-slot";

/// A parent with an erased slot.
struct P {
    mods: Slot,
    #[allow(dead_code)]
    note: Noisy,
}
impl Host for P {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}

fn make_p(registry: &Registry, log: &Log) -> P {
    registry.build(|mods| P { mods, note: Noisy::new("parent", log) })
}

// ------------------------------------------------------------------ p1: panic in a constructor
fn p1() {
    let log = new_log();
    let fail = Rc::new(Cell::new(true));
    let mut r = Registry::new();
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("first", &log)
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("second", &log)
    });
    r.attach({
        let (log, fail) = (log.clone(), fail.clone());
        move |_, _: &mut P| {
            if fail.get() {
                panic!("bomb");
            }
            Noisy::new("third", &log)
        }
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("never", &log)
    });
    let before = live();
    let result = caught(|| make_p(&r, &log));
    let order = take(&log);
    let ok = result.is_err() && order == ["second", "first", "parent"] && live() == before;
    report(C, "p1a panic-in-constructor", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live after {}", live() - before));

    for _ in 0..1000 {
        let _ = caught(|| make_p(&r, &log));
    }
    take(&log);
    fail.set(false);
    let mut parent = make_p(&r, &log);
    let children = parent.slot().len();
    drop(parent);
    let order = take(&log);
    let ok = children == 4 && order == ["never", "third", "second", "first", "parent"] && live() == before;
    report(C, "p1b registry-usable-after-1001-panics", if ok { "OK" } else { "DEFECT" }, format!("children {children}, drops {order:?}, live {}", live() - before));
}

struct Outer {
    mods: Slot,
    #[allow(dead_code)]
    note: Noisy,
}
impl Host for Outer {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}
struct Inner {
    mods: Slot,
    #[allow(dead_code)]
    note: Noisy,
}
impl Host for Inner {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}

fn p1c() {
    let log = new_log();
    let mut r = Registry::new();
    r.attach({
        let log = log.clone();
        move |_, _: &mut Outer| Noisy::new("outer-child-1", &log)
    });
    r.attach({
        let log = log.clone();
        move |registry, _: &mut Outer| registry.build(|mods| Inner { mods, note: Noisy::new("inner", &log) })
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut Inner| Noisy::new("inner-child-1", &log)
    });
    r.attach(|_, _: &mut Inner| -> u64 { panic!("inner bomb") });
    let before = live();
    let result = caught(|| r.build(|mods| Outer { mods, note: Noisy::new("outer", &log) }));
    let order = take(&log);
    let ok = result.is_err() && order == ["inner-child-1", "inner", "outer-child-1", "outer"] && live() == before;
    report(C, "p1c nested-panic", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));
    // The nesting counter must be back at zero: 127 nested builds still fit.
    let result = caught(|| nest_quiet(127));
    report(C, "p1e nesting-counter-restored", if result.is_ok() { "OK" } else { "DEFECT" }, format!("{:?}", result.map(|_| "127 nested builds ok")));
}

// ------------------------------------------------------------------ p2: a mod's drop panics
fn p2() {
    let log = new_log();
    let mut r = Registry::new();
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("first", &log)
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("second", &log)
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::bomb("third-bomb", &log)
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("fourth", &log)
    });
    let before = live();
    let parent = make_p(&r, &log);
    let result = caught(|| drop(parent));
    let order = take(&log);
    let ok = result.is_err() && order == ["fourth", "third-bomb", "second", "first", "parent"] && live() == before;
    report(C, "p2 child-drop-panics", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));

    let mut parent = make_p(&r, &log);
    let result = caught(|| parent.slot().clear());
    let order = take(&log);
    let ok = result.is_err() && order == ["fourth", "third-bomb", "second", "first"] && live() == before + 1;
    report(C, "p2b child-drop-panics-in-clear", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}, mods left {}", live() - before, parent.slot().len()));
    drop(parent);
    take(&log);
}

// ------------------------------------------------------------------ p3: a parent with its own Drop impl
struct Session {
    mods: Slot,
    log: Log,
}
impl Host for Session {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.log.borrow_mut().push("parent (its Drop impl)".to_string());
    }
}

fn p3() {
    let log = new_log();
    let mut r = Registry::new();
    r.attach({
        let log = log.clone();
        move |_, _: &mut Session| Noisy::new("child", &log)
    });
    let session = r.build(|mods| Session { mods, log: log.clone() });
    drop(session);
    let order = take(&log);
    let ok = order == ["child", "parent (its Drop impl)"];
    report(C, "p3 parent-with-Drop-impl", if ok { "OK" } else { "HAZARD" }, format!("drops {order:?}: the parent's Drop runs while its mods are alive unless it clears the slot itself"));
}

// ------------------------------------------------------------------ p4: what a holder / a mod can do to the slot
struct Named {
    mods: Slot,
    name: &'static str,
}
impl Host for Named {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}
struct Tag(&'static str);

fn p4() {
    let mut r = Registry::new();
    r.attach(|_, parent: &mut Named| Tag(parent.name));
    let mut a = r.build(|mods| Named { mods, name: "a" });
    let mut b = r.build(|mods| Named { mods, name: "b" });
    std::mem::swap(a.slot(), b.slot());
    let carried = a.slot().get::<Tag>().map(|tag| tag.0).unwrap_or("?");
    report(
        C,
        "p4 swap-slots-of-two-parents",
        "HOLE",
        format!("compiles and runs (Host::slot is public): parent `{}` now carries the mod built for `{carried}`", a.name),
    );
    // a later mod's constructor clears the mods seated before it
    let log = new_log();
    let mut r = Registry::new();
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("first", &log)
    });
    r.patch(|_, parent: &mut P| parent.slot().clear());
    let mut parent = make_p(&r, &log);
    report(C, "p4b constructor-clears-earlier-mods", "HOLE", format!("mods left after build: {}, dropped during build: {:?}", parent.slot().len(), take(&log)));
    drop(parent);
    // a mod replaces the parent it is given by a fully built one: later mods apply twice
    let mut r = Registry::new();
    let first = Rc::new(Cell::new(true));
    r.patch({
        let first = first.clone();
        move |registry, window: &mut Window| {
            if first.replace(false) {
                *window = open_window(registry, "replacement");
            }
        }
    });
    mod_logger::register(&mut r, None);
    let window = open_window(&r, "original");
    report(C, "p4c mod-replaces-parent-with-built-one", "HOLE", format!("window `{}` has {} mods (one logger registered); renders `{}`", window.title, window.mod_count(), window.render()));
}

// ------------------------------------------------------------------ p5: duplicates
fn same_sig_a(_: &Registry, _: &mut Named) -> u32 {
    1
}
fn same_sig_b(_: &Registry, _: &mut Named) -> u32 {
    2
}

fn p5() {
    let result = caught(|| {
        let mut r = Registry::new();
        for name in ["a", "b", "c"] {
            r.attach(move |_, _: &mut Named| Tag(name));
        }
        r.build(|mods| Named { mods, name: "x" }).slot().len()
    });
    report(C, "p5a one-closure-expression-three-captures", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?}"));
    let result = caught(|| {
        let mut r = Registry::new();
        r.attach(same_sig_a as fn(&Registry, &mut Named) -> u32);
        r.attach(same_sig_b as fn(&Registry, &mut Named) -> u32);
        r.build(|mods| Named { mods, name: "x" }).slot().len()
    });
    report(C, "p5b two-functions-as-fn-pointers", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?}"));
    let result = caught(|| {
        let mut r = Registry::new();
        r.attach(same_sig_a);
        r.attach(same_sig_b);
        r.build(|mods| Named { mods, name: "x" }).slot().len()
    });
    report(C, "p5c two-function-items", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?}"));
    let result = caught(|| {
        let mut r = Registry::new();
        mod_theme::register(&mut r);
        mod_theme::register(&mut r);
    });
    report(C, "p5d same-registration-twice", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?}"));
}

// ------------------------------------------------------------------ p6: registering while a parent exists
fn p6() {
    let mut r = Registry::new();
    let early = open_window(&r, "early");
    let result = caught(|| {
        mod_theme::register(&mut r);
        mod_logger::register(&mut r, None);
    });
    let late = open_window(&r, "late");
    report(
        C,
        "p6 register-while-parent-alive",
        if result.is_err() { "REJECTED" } else { "ACCEPTED-SILENTLY" },
        format!(
            "the window that was alive: theme {:?}, {} mods, renders `{}`; a new one: theme {:?}, {} mods",
            early.theme,
            early.mod_count(),
            early.render(),
            late.theme,
            late.mod_count()
        ),
    );
    let _ = Theme::Dark;
}

// ------------------------------------------------------------------ many mods on one parent
thread_local! {
    static CHILD_DROPS: Cell<usize> = const { Cell::new(0) };
}
struct Big {
    mods: Slot,
}
impl Host for Big {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}
struct Child(#[allow(dead_code)] usize);
impl Drop for Child {
    fn drop(&mut self) {
        CHILD_DROPS.with(|drops| drops.set(drops.get() + 1));
    }
}
fn ctor<const K: usize>(_: &Registry, _: &mut Big) -> Child {
    Child(K)
}
fn reg<const K: usize>(b: &mut Registry, n: usize) {
    if K < n {
        b.attach(ctor::<K>);
    }
}
fn register_many(b: &mut Registry, n: usize) {
    include!("../../../common/gen_many.rs");
}

fn many(n: usize) {
    let start = Instant::now();
    let mut r = Registry::new();
    register_many(&mut r, n);
    let registered = start.elapsed();
    let start = Instant::now();
    let mut parent = r.build(|mods| Big { mods });
    let created = start.elapsed();
    let children = parent.slot().len();
    println!("PROBE {C} many n={n} registered in {registered:?}, created in {created:?}, children={children}; dropping...");
    let start = Instant::now();
    drop(parent);
    let dropped = start.elapsed();
    let drops = CHILD_DROPS.with(Cell::get);
    println!("PROBE {C} many n={n} OK: dropped {drops} children in {dropped:?}");
}

// ------------------------------------------------------------------ nesting
thread_local! {
    static DEEPEST: Cell<usize> = const { Cell::new(usize::MAX) };
}
struct Folder {
    mods: Slot,
    depth: u32,
}
impl Host for Folder {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}
struct BigFolder {
    mods: Slot,
    depth: u32,
    #[allow(dead_code)]
    pad: [u8; 8192],
}
impl Host for BigFolder {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}

fn nest_registry() -> Registry {
    let mut r = Registry::new();
    r.attach(|registry, folder: &mut Folder| {
        DEEPEST.with(|deepest| deepest.set(deepest.get().min(stack_mark())));
        let depth = folder.depth;
        (depth > 0).then(|| registry.build(|mods| Folder { mods, depth: depth - 1 }))
    });
    r
}

fn nest_quiet(depth: u32) -> Folder {
    nest_registry().build(|mods| Folder { mods, depth })
}

fn nest(depth: u32) {
    let r = nest_registry();
    let top = stack_mark();
    println!("PROBE {C} nest depth={depth}: creating...");
    let result = caught(|| r.build(|mods| Folder { mods, depth }));
    match result {
        Err(message) => println!("PROBE {C} nest depth={depth} PANIC: {message}"),
        Ok(root) => {
            let used = top - DEEPEST.with(Cell::get);
            let mut levels = 1;
            let mut folder = &root;
            while let Some(Some(child)) = folder.mods.get::<Option<Folder>>() {
                levels += 1;
                folder = child;
            }
            println!(
                "PROBE {C} nest depth={depth} created {levels} levels, stack used {used} bytes ({} per level); dropping...",
                used / levels
            );
            drop(root);
            println!("PROBE {C} nest depth={depth} OK: created and dropped");
        }
    }
}

fn bignest(depth: u32) {
    let mut r = Registry::new();
    r.attach(|registry, folder: &mut BigFolder| {
        DEEPEST.with(|deepest| deepest.set(deepest.get().min(stack_mark())));
        let depth = folder.depth;
        (depth > 0).then(|| Box::new(registry.build(|mods| BigFolder { mods, depth: depth - 1, pad: [0; 8192] })))
    });
    let top = stack_mark();
    println!("PROBE {C} bignest depth={depth}: creating 8 KB parents...");
    let result = caught(|| r.build(|mods| BigFolder { mods, depth, pad: [0; 8192] }));
    match result {
        Err(message) => println!("PROBE {C} bignest depth={depth} PANIC: {message}"),
        Ok(root) => {
            let used = top - DEEPEST.with(Cell::get);
            println!("PROBE {C} bignest depth={depth} OK: stack used {used} bytes ({} per level)", used / (depth as usize + 1));
            drop(root);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize| args.get(index).and_then(|arg| arg.parse::<usize>().ok()).expect("a number");
    match args.first().map(String::as_str) {
        None => {
            p1();
            p1c();
            p2();
            p3();
            p4();
            p5();
            p6();
        }
        Some("many") => many(number(1)),
        Some("nest") => nest(number(1) as u32),
        Some("bignest") => bignest(number(1) as u32),
        Some(other) => panic!("unknown probe {other}"),
    }
}
