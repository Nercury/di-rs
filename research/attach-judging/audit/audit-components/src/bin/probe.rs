//! Break-it probes for attach-components.

#[path = "../../../common/probe_common.rs"]
mod pc;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use di::{Registry, Scope};
use editor_core::{Theme, Window, WindowOps};
use pc::*;

const C: &str = "components";

struct P(#[allow(dead_code)] Noisy);

// distinct component types
struct First(#[allow(dead_code)] Noisy);
struct Second(#[allow(dead_code)] Noisy);
struct Third(#[allow(dead_code)] Noisy);
struct Fourth(#[allow(dead_code)] Noisy);

// ------------------------------------------------------------------ p1: panic in a constructor
fn p1() {
    let log = new_log();
    let fail = Rc::new(Cell::new(true));
    let mut r = Registry::new();
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| First(Noisy::new("first", &log))
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Second(Noisy::new("second", &log))
    });
    r.attach({
        let (log, fail) = (log.clone(), fail.clone());
        move |_, _: &mut P| {
            if fail.get() {
                panic!("bomb");
            }
            Third(Noisy::new("third", &log))
        }
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Fourth(Noisy::new("never", &log))
    });
    let before = live();
    let result = caught(|| r.create(P(Noisy::new("parent", &log))));
    let order = take(&log);
    let ok = result.is_err() && order == ["second", "first", "parent"] && live() == before;
    report(C, "p1a panic-in-constructor", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live after {}", live() - before));

    for _ in 0..1000 {
        let _ = caught(|| r.create(P(Noisy::new("parent", &log))));
    }
    take(&log);
    fail.set(false);
    let scope = r.create(P(Noisy::new("parent", &log)));
    let children = scope.component_count();
    drop(scope);
    let order = take(&log);
    let ok = children == 4 && order == ["never", "third", "second", "first", "parent"] && live() == before;
    report(C, "p1b registry-usable-after-1001-panics", if ok { "OK" } else { "DEFECT" }, format!("children {children}, drops {order:?}, live {}", live() - before));

    // registration still possible after the panics (no scope of P is alive)
    let result = caught(|| {
        r.patch(|_, _: &mut P| {});
    });
    report(C, "p1d register-after-panics", if result.is_ok() { "OK" } else { "DEFECT" }, format!("{result:?}"));
}

struct Outer(#[allow(dead_code)] Noisy);
struct Inner(#[allow(dead_code)] Noisy);

fn p1c() {
    let log = new_log();
    let mut r = Registry::new();
    r.attach({
        let log = log.clone();
        move |_, _: &mut Outer| First(Noisy::new("outer-child-1", &log))
    });
    r.attach({
        let log = log.clone();
        move |registry, _: &mut Outer| registry.create(Inner(Noisy::new("inner", &log)))
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut Inner| Second(Noisy::new("inner-child-1", &log))
    });
    r.attach(|_, _: &mut Inner| -> u64 { panic!("inner bomb") });
    let before = live();
    let result = caught(|| r.create(Outer(Noisy::new("outer", &log))));
    let order = take(&log);
    let ok = result.is_err() && order == ["inner-child-1", "inner", "outer-child-1", "outer"] && live() == before;
    report(C, "p1c nested-panic", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));
    // the nesting counter was restored: a good create still nests
    let result = caught(|| {
        let mut depth_ok = Registry::new();
        depth_ok.attach(|_, _: &mut Inner| 1u8);
        depth_ok.create(Inner(Noisy::new("x", &new_log()))).component_count()
    });
    report(C, "p1e fresh-registry", if result == Ok(1) { "OK" } else { "DEFECT" }, format!("{result:?}"));
}

// ------------------------------------------------------------------ p2: a component's drop panics
fn p2() {
    let log = new_log();
    let mut r = Registry::new();
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| First(Noisy::new("first", &log))
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Second(Noisy::new("second", &log))
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Third(Noisy::bomb("third-bomb", &log))
    });
    r.attach({
        let log = log.clone();
        move |_, _: &mut P| Fourth(Noisy::new("fourth", &log))
    });
    let before = live();
    let scope = r.create(P(Noisy::new("parent", &log)));
    let result = caught(|| drop(scope));
    let order = take(&log);
    let ok = result.is_err() && order == ["fourth", "third-bomb", "second", "first", "parent"] && live() == before;
    report(C, "p2 child-drop-panics", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));

    let scope = r.create(P(Noisy::new("parent", &log)));
    let result = caught(|| scope.into_parent());
    let order = take(&log);
    let ok = result.is_err() && order == ["fourth", "third-bomb", "second", "first", "parent"] && live() == before;
    report(C, "p2b child-drop-panics-in-into_parent", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));
}

// ------------------------------------------------------------------ p4: parent swapped under its components
struct Named {
    name: &'static str,
}
struct Tag(&'static str);

fn p4() {
    let mut r = Registry::new();
    r.attach(|_, parent: &mut Named| Tag(parent.name));
    let mut a = r.create(Named { name: "a" });
    let unrelated = Named { name: "never-went-through-the-registry" };
    let old = std::mem::replace(&mut *a, unrelated);
    report(
        C,
        "p4 mem::replace-through-DerefMut",
        "HOLE",
        format!(
            "compiles and runs: scope now holds parent `{}` with the component built for `{}`; the old parent `{}` left without its components",
            a.name,
            a.get::<Tag>().map(|tag| tag.0).unwrap_or("?"),
            old.name
        ),
    );
    // a write through DerefMut bypasses the event
    let mut registry = Registry::new();
    mod_logger::register(&mut registry, None);
    let mut window = registry.create(Window::new("w"));
    window.size = (1, 1);
    let silent = window.render();
    window.resize(2, 2);
    let counted = window.render();
    report(C, "p4b field-write-bypasses-hooks", "NOTE", format!("after `window.size = (1,1)`: `{silent}`; after resize(2,2): `{counted}`"));
}

// ------------------------------------------------------------------ p5: duplicates
fn p5() {
    let result = caught(|| {
        let mut r = Registry::new();
        for name in ["a", "b", "c"] {
            r.attach(move |_, _: &mut Named| Tag(name));
        }
        r.create(Named { name: "x" }).component_count()
    });
    report(C, "p5a one-closure-expression-three-captures", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?}"));
    // two unrelated mods that attach the same component type
    let result = caught(|| {
        let mut r = Registry::new();
        r.attach(|_, _: &mut Named| String::from("mod A's label"));
        r.attach(|_, _: &mut Named| String::from("mod B's label"));
        r.create(Named { name: "x" }).component_count()
    });
    report(C, "p5b two-mods-same-component-type", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?}"));
    // the same patch registration twice
    let result = caught(|| {
        let mut twice = Registry::new();
        for _ in 0..2 {
            twice.patch(|_, n: &mut u32| *n += 1);
        }
        *twice.create(0u32)
    });
    report(C, "p5d same-patch-twice", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?} (the patch ran this many times)"));
}

// ------------------------------------------------------------------ p6: registering while a scope exists
fn p6() {
    // (a) the parent type already had a plan when the scope was made
    let mut r = Registry::new();
    r.patch(|_, w: &mut Window| w.theme = Theme::Dark);
    let alive = r.create(Window::new("early"));
    let result = caught(|| {
        r.attach(|_, _: &mut Window| 7u8);
    });
    report(C, "p6a register-while-scope-alive (type had mods)", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?}"));
    drop(alive);

    // (b) the parent type had no plan yet when the scope was made
    let mut r = Registry::new();
    let mut early = r.create(Window::new("early"));
    let result = caught(|| {
        mod_theme::register(&mut r);
        mod_logger::register(&mut r, None);
    });
    let late = r.create(Window::new("late"));
    early.resize(10, 10);
    let early_render = early.render();
    report(
        C,
        "p6b register-while-scope-alive (type had no mods yet)",
        if result.is_err() { "REJECTED" } else { "ACCEPTED-SILENTLY" },
        format!(
            "registration {:?}; the scope that was alive renders `{early_render}` (theme {:?}, {} components), a new one has theme {:?} and {} components",
            result.map(|_| "ok"),
            early.theme,
            early.component_count(),
            late.theme,
            late.component_count()
        ),
    );
}

// ------------------------------------------------------------------ many components on one parent
thread_local! {
    static CHILD_DROPS: Cell<usize> = const { Cell::new(0) };
}
struct Big(#[allow(dead_code)] u8);
struct Child<const K: usize>(#[allow(dead_code)] usize);
impl<const K: usize> Drop for Child<K> {
    fn drop(&mut self) {
        CHILD_DROPS.with(|drops| drops.set(drops.get() + 1));
    }
}
fn reg<const K: usize>(b: &mut Registry, n: usize) {
    if K < n {
        b.attach(|_, _: &mut Big| Child::<K>(K));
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
    let scope = r.create(Big(0));
    let created = start.elapsed();
    let children = scope.component_count();
    println!("PROBE {C} many n={n} registered in {registered:?}, created in {created:?}, children={children}; dropping...");
    let start = Instant::now();
    drop(scope);
    let dropped = start.elapsed();
    let drops = CHILD_DROPS.with(Cell::get);
    println!("PROBE {C} many n={n} OK: dropped {drops} children in {dropped:?}");
}

// ------------------------------------------------------------------ nesting
thread_local! {
    static DEEPEST: Cell<usize> = const { Cell::new(usize::MAX) };
}
struct Folder {
    depth: u32,
}
struct BigFolder {
    depth: u32,
    #[allow(dead_code)]
    pad: [u8; 8192],
}

fn nest(depth: u32) {
    let mut r = Registry::new();
    r.attach(|registry, folder: &mut Folder| {
        DEEPEST.with(|deepest| deepest.set(deepest.get().min(stack_mark())));
        (folder.depth > 0).then(|| registry.create(Folder { depth: folder.depth - 1 }))
    });
    let top = stack_mark();
    println!("PROBE {C} nest depth={depth}: creating...");
    let result = caught(|| r.create(Folder { depth }));
    match result {
        Err(message) => println!("PROBE {C} nest depth={depth} PANIC: {message}"),
        Ok(root) => {
            let used = top - DEEPEST.with(Cell::get);
            let mut levels = 1;
            let mut folder = &root;
            while let Some(Some(child)) = folder.get::<Option<Scope<Folder>>>() {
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
        (folder.depth > 0).then(|| Box::new(registry.create(BigFolder { depth: folder.depth - 1, pad: [0; 8192] })))
    });
    let top = stack_mark();
    println!("PROBE {C} bignest depth={depth}: creating 8 KB parents...");
    let result = caught(|| r.create(BigFolder { depth, pad: [0; 8192] }));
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
