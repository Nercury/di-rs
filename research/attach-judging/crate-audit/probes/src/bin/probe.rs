//! Break-it probes for the `di` crate at the repository root: `../final-audit/probes/src/bin/
//! probe.rs`, the probes the research build in research/attach faced, ported to the call forms
//! of the crate. What a registered closure captures is `Send + Sync` here (the log is an
//! `Arc<Mutex<..>>`, a switch an `AtomicBool`); parents and children keep their `Rc`s.
//! `../probes.sh` compares what this prints with what the research build printed.
//!
//! `probe` runs every probe that returns and prints one line each:
//! `PROBE crate <id> <verdict>: <detail>`. Verdicts: `OK` (the guarantee held), `DEFECT` (it did
//! not), `HOLE` (compiles and runs although it breaks what the design promises), `NOTE` (a trap
//! or a cost worth knowing), `ACCEPTED` / `REJECTED` (what a registration did).
//! `probe <name>` runs one probe that ends the process: `double-bomb`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use di::{Builder, Cx, Event, EventMut, Registry, Scope};
use editor_core::{Window, WindowOps};
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;
use probes::*;

const C: &str = "crate";

// ------------------------------------------------------------------ a counting allocator
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static LAST: [AtomicUsize; 16] = [const { AtomicUsize::new(0) }; 16];

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let index = ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size(), Relaxed);
        LAST[index % LAST.len()].store(layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        FREES.fetch_add(1, Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    // Counted the way the build's own harness counts: a call of its own, and the growth in bytes.
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(new_size.saturating_sub(layout.size()), Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Heap {
    /// Calls to `alloc`.
    allocs: usize,
    /// Calls to `realloc`.
    reallocs: usize,
    frees: usize,
    bytes: usize,
}

fn heap() -> Heap {
    Heap {
        allocs: ALLOCS.load(Relaxed),
        reallocs: REALLOCS.load(Relaxed),
        frees: FREES.load(Relaxed),
        bytes: BYTES.load(Relaxed),
    }
}

/// Allocations, frees and bytes of `f`, and the sizes of its (up to 16) allocations in order.
fn counted<R>(f: impl FnOnce() -> R) -> (R, Heap, Vec<usize>) {
    let before = heap();
    let result = f();
    let after = heap();
    let made = after.allocs - before.allocs;
    let sizes = (0..made.min(LAST.len())).map(|i| LAST[(before.allocs + i) % LAST.len()].load(Relaxed)).collect();
    let spent = Heap {
        allocs: made,
        reallocs: after.reallocs - before.reallocs,
        frees: after.frees - before.frees,
        bytes: after.bytes - before.bytes,
    };
    (result, spent, sizes)
}

fn verdict(ok: bool) -> &'static str {
    if ok { "OK" } else { "DEFECT" }
}

// ------------------------------------------------------------------ shared types
struct P(#[allow(dead_code)] Noisy);
struct First(#[allow(dead_code)] Noisy);
struct Second(#[allow(dead_code)] Noisy);
struct Third(#[allow(dead_code)] Noisy);
struct Fourth(#[allow(dead_code)] Noisy);

fn four(builder: &mut Builder, log: &Log, bomb: usize, fail: Option<Arc<AtomicBool>>) {
    let name = |index: usize, plain: &'static str, armed: &'static str| if bomb == index { armed } else { plain };
    let make = move |index: usize, name: &'static str, log: &Log| {
        if bomb == index { Noisy::bomb(name, log) } else { Noisy::new(name, log) }
    };
    let (n1, n2, n3, n4) = (
        name(1, "first", "first-bomb"),
        name(2, "second", "second-bomb"),
        name(3, "third", "third-bomb"),
        name(4, "fourth", "fourth-bomb"),
    );
    builder.attach({
        let log = log.clone();
        move |_, _: &mut P| First(make(1, n1, &log))
    });
    builder.attach({
        let log = log.clone();
        move |_, _: &mut P| Second(make(2, n2, &log))
    });
    builder.attach({
        let log = log.clone();
        move |_, _: &mut P| {
            if fail.as_ref().is_some_and(|fail| fail.load(Relaxed)) {
                panic!("bomb");
            }
            Third(make(3, n3, &log))
        }
    });
    builder.attach({
        let log = log.clone();
        move |_, _: &mut P| Fourth(make(4, n4, &log))
    });
}

// ------------------------------------------------------------------ p1: panic in a constructor
fn p1() {
    let log = new_log();
    let fail = Arc::new(AtomicBool::new(true));
    let mut b = Builder::new();
    four(&mut b, &log, 0, Some(fail.clone()));
    let r = b.build();
    let cx = r.cx();
    let before = live();
    let result = caught(|| cx.create(P(Noisy::new("parent", &log))));
    let order = take(&log);
    let ok = result.is_err() && order == ["second", "first", "parent"] && live() == before;
    report(C, "p1a panic-in-constructor", verdict(ok), format!("drops {order:?}, live after {}", live() - before));

    for _ in 0..1000 {
        let _ = caught(|| cx.create(P(Noisy::new("parent", &log))));
    }
    let dropped = take(&log).len();
    fail.store(false, Relaxed);
    let scope = cx.create(P(Noisy::new("parent", &log)));
    let children = Scope::child_count(&scope);
    drop(scope);
    let order = take(&log);
    let ok = children == 4
        && dropped == 3000
        && order == ["fourth", "third", "second", "first", "parent"]
        && live() == before;
    report(
        C,
        "p1b registry-usable-after-1001-panics",
        verdict(ok),
        format!(
            "1000 failed creates dropped {dropped} values; then children {children}, drops {order:?}, live {}",
            live() - before
        ),
    );
}

struct Outer(#[allow(dead_code)] Noisy);
struct Inner(#[allow(dead_code)] Noisy);

fn p1c() {
    let log = new_log();
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, _: &mut Outer| First(Noisy::new("outer-child-1", &log))
    });
    b.attach({
        let log = log.clone();
        move |cx, _: &mut Outer| cx.create(Inner(Noisy::new("inner", &log)))
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut Inner| Second(Noisy::new("inner-child-1", &log))
    });
    b.attach(|_, _: &mut Inner| -> u64 { panic!("inner bomb") });
    let r = b.build();
    let before = live();
    let result = caught(|| r.cx().create(Outer(Noisy::new("outer", &log))));
    let order = take(&log);
    let ok = result.is_err() && order == ["inner-child-1", "inner", "outer-child-1", "outer"] && live() == before;
    report(C, "p1c nested-panic", verdict(ok), format!("drops {order:?}, live {}", live() - before));
}

/// A failed create frees what it allocated: heap blocks before and after 1000 failed creates.
struct Heavy(#[allow(dead_code)] String);

fn p1d() {
    let mut b = Builder::new();
    b.attach(|_, heavy: &mut Heavy| vec![heavy.0.len(); 8]);
    b.attach(|_, heavy: &mut Heavy| heavy.0.clone());
    b.attach(|cx, _: &mut Heavy| cx.create(Deep(Box::new(1))));
    b.attach(|_, _: &mut Deep| Box::new(2u16));
    b.attach(|_, _: &mut Heavy| -> Box<u64> { panic!("the fourth constructor failed") });
    let r = b.build();
    let cx = r.cx();
    let run = || {
        let result = caught(|| cx.create(Heavy("a parent that owns heap memory".to_string())));
        drop(result);
    };
    run(); // whatever the first panic of the process allocates once
    let (_, during, _) = counted(|| {
        for _ in 0..1000 {
            run();
        }
    });
    let ok = during.allocs == during.frees && during.allocs >= 7000;
    report(
        C,
        "p1d failed-create-frees-everything",
        verdict(ok),
        format!(
            "1000 failed creates (2 children, a nested scope with a child, then a panic): {} allocations, {} frees",
            during.allocs, during.frees
        ),
    );
}

struct Deep(#[allow(dead_code)] Box<u8>);

// ------------------------------------------------------------------ p2: a child's drop panics
fn p2() {
    let expected = |bomb: usize| -> Vec<&'static str> {
        let mut names = vec!["fourth", "third", "second", "first"];
        let armed = ["fourth-bomb", "third-bomb", "second-bomb", "first-bomb"];
        names[4 - bomb] = armed[4 - bomb];
        names.push("parent");
        names
    };
    for bomb in [3usize, 4, 1] {
        let log = new_log();
        let mut b = Builder::new();
        four(&mut b, &log, bomb, None);
        let r = b.build();
        let cx = r.cx();
        let before = live();
        let scope = cx.create(P(Noisy::new("parent", &log)));
        let result = caught(|| drop(scope));
        let order = take(&log);
        let ok = result.is_err() && order == expected(bomb) && live() == before;
        report(
            C,
            &format!("p2a child-drop-panics (child {bomb} of 4)"),
            verdict(ok),
            format!("drops {order:?}, live {}", live() - before),
        );

        let scope = cx.create(P(Noisy::new("parent", &log)));
        let result = caught(|| Scope::into_parent(scope));
        let order = take(&log);
        let ok = result.is_err() && order == expected(bomb) && live() == before;
        report(
            C,
            &format!("p2b child-drop-panics-in-into_parent (child {bomb} of 4)"),
            verdict(ok),
            format!("drops {order:?}, live {}", live() - before),
        );
    }
}

/// The node of a child whose destructor panics is still freed.
struct Grenade(#[allow(dead_code)] Box<u32>);
impl Drop for Grenade {
    fn drop(&mut self) {
        panic!("grenade");
    }
}
struct Keeper(#[allow(dead_code)] Vec<u8>);

fn p2c() {
    let mut b = Builder::new();
    b.attach(|_, _: &mut Heavy| Keeper(vec![1; 40]));
    b.attach(|_, _: &mut Heavy| Grenade(Box::new(7)));
    b.attach(|_, _: &mut Heavy| vec![2u8; 24]);
    let r = b.build();
    let cx = r.cx();
    let run = || {
        let scope = cx.create(Heavy("parent".to_string()));
        let result = caught(|| drop(scope));
        assert!(result.is_err());
    };
    run();
    let (_, during, _) = counted(|| {
        for _ in 0..1000 {
            run();
        }
    });
    let ok = during.allocs == during.frees;
    report(
        C,
        "p2c destructor-panic-leaks-nothing",
        verdict(ok),
        format!("1000 scopes whose second child panics in Drop: {} allocations, {} frees", during.allocs, during.frees),
    );
}

/// A destructor panic inside a nested scope: the order across both levels.
fn p2d() {
    let log = new_log();
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, _: &mut Outer| First(Noisy::new("outer-A", &log))
    });
    b.attach({
        let log = log.clone();
        move |cx, _: &mut Outer| cx.create(Inner(Noisy::new("inner", &log)))
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut Outer| Third(Noisy::new("outer-B", &log))
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut Inner| First(Noisy::new("inner-X", &log))
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut Inner| Second(Noisy::bomb("inner-bomb", &log))
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut Inner| Third(Noisy::new("inner-Y", &log))
    });
    let r = b.build();
    let before = live();
    let scope = r.cx().create(Outer(Noisy::new("outer", &log)));
    let result = caught(|| drop(scope));
    let order = take(&log);
    let ok = result.is_err()
        && order == ["outer-B", "inner-Y", "inner-bomb", "inner-X", "inner", "outer-A", "outer"]
        && live() == before;
    report(
        C,
        "p2d destructor-panic-in-a-nested-scope",
        verdict(ok),
        format!("drops {order:?}, live {}", live() - before),
    );
}

/// A parent with its own Drop impl: it must run after the children (embedded-slot's hazard).
struct Proud {
    log: Log,
    bomb: bool,
}
impl Drop for Proud {
    fn drop(&mut self) {
        push(&self.log, "parent (its Drop impl)".to_string());
        if self.bomb {
            panic!("the parent panics while it is dropped");
        }
    }
}

fn p3() {
    let log = new_log();
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, _: &mut Proud| First(Noisy::new("child-1", &log))
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut Proud| Second(Noisy::new("child-2", &log))
    });
    let r = b.build();
    let scope = r.cx().create(Proud { log: log.clone(), bomb: false });
    drop(scope);
    let order = take(&log);
    let ok = order == ["child-2", "child-1", "parent (its Drop impl)"];
    report(C, "p3a parent-with-Drop-impl", verdict(ok), format!("drops {order:?}"));

    let before = live();
    let scope = r.cx().create(Proud { log: log.clone(), bomb: true });
    let result = caught(|| drop(scope));
    let order = take(&log);
    let ok = result.is_err() && order == ["child-2", "child-1", "parent (its Drop impl)"] && live() == before;
    report(C, "p3b parent-Drop-panics", verdict(ok), format!("drops {order:?}, live {}", live() - before));
}

// ------------------------------------------------------------------ p4: the parent replaced under its children
struct Named {
    name: &'static str,
    log: Option<Log>,
}
impl Drop for Named {
    fn drop(&mut self) {
        if let Some(log) = &self.log {
            push(&log, format!("parent {}", self.name));
        }
    }
}
struct Tag(&'static str, Option<Log>);
impl Drop for Tag {
    fn drop(&mut self) {
        if let Some(log) = &self.1 {
            push(&log, format!("tag built for {}", self.0));
        }
    }
}
enum Rename {}
impl EventMut for Rename {
    type Parent = Named;
    type Args<'a> = ();
}

fn p4() {
    let log = new_log();
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, parent: &mut Named| Tag(parent.name, Some(log.clone()))
    })
    .on_mut::<Rename>(|_, parent, _, _| *parent = Named { name: "installed-by-a-hook", log: None });
    let r = b.build();
    let cx = r.cx();
    let mut a = cx.create(Named { name: "a", log: Some(log.clone()) });
    let unrelated = Named { name: "never-went-through-the-registry", log: Some(log.clone()) };
    let old = std::mem::replace(&mut *a, unrelated);
    let holds = (a.name, Scope::child::<Tag>(&a).map(|tag| tag.0).unwrap_or("?"));
    drop(old);
    drop(a);
    let order = take(&log);
    report(
        C,
        "p4a mem::replace-through-DerefMut",
        "HOLE",
        format!(
            "compiles and runs: the scope held parent `{}` with the child built for `{}`; drops {order:?}: the original parent died before its child",
            holds.0, holds.1
        ),
    );

    let mut one = cx.create(Named { name: "one", log: None });
    let mut two = cx.create(Named { name: "two", log: None });
    std::mem::swap(&mut *one, &mut *two);
    report(
        C,
        "p4b mem::swap-of-two-parents",
        "HOLE",
        format!(
            "scope one: parent `{}` with the child built for `{}`; scope two: parent `{}` with the child built for `{}`",
            one.name,
            Scope::child::<Tag>(&one).map(|tag| tag.0).unwrap_or("?"),
            two.name,
            Scope::child::<Tag>(&two).map(|tag| tag.0).unwrap_or("?")
        ),
    );

    let mut c = cx.create(Named { name: "c", log: None });
    cx.emit_mut::<Rename>(&mut c, &mut ());
    report(
        C,
        "p4c a-hook-replaces-the-parent",
        "HOLE",
        format!(
            "an exclusive hook did `*parent = ..`: parent `{}` with the child built for `{}`: every mod can do what DerefMut lets the holder do",
            c.name,
            Scope::child::<Tag>(&c).map(|tag| tag.0).unwrap_or("?")
        ),
    );

    // a field written through DerefMut passes the hooks by
    let mut builder = Builder::new();
    mod_logger::register(&mut builder, None);
    let registry = builder.build();
    let cx = registry.cx();
    let mut window = cx.create(Window::new("w"));
    window.size = (1, 1);
    let silent = window.render(cx);
    window.resize(cx, 2, 2);
    let counted = window.render(cx);
    report(
        C,
        "p4d field-write-bypasses-hooks",
        "NOTE",
        format!("after `window.size = (1,1)`: `{silent}`; after resize(2,2): `{counted}`"),
    );

    // into_parent and create again: the patches run a second time
    let mut builder = Builder::new();
    builder.attach(|_, window: &mut Window| window.size.0 += 1);
    let registry = builder.build();
    let cx = registry.cx();
    let window = Scope::into_parent(cx.create(Window::new("w")));
    let again = cx.create(window);
    report(
        C,
        "p4e into_parent-then-create-again",
        "NOTE",
        format!(
            "a parent taken out and put back is patched again: width {} after two creates (800 + 1 + 1)",
            again.size.0
        ),
    );
}

// ------------------------------------------------------------------ p5: duplicates
fn same_sig_a(_: Cx<'_>, _: &mut Named) -> u32 {
    1
}
fn same_sig_b(_: Cx<'_>, _: &mut Named) -> u32 {
    2
}
struct Label(#[allow(dead_code)] String);

fn p5() {
    let named = || Named { name: "x", log: None };
    let result = caught(|| {
        let mut b = Builder::new();
        for name in ["a", "b", "c"] {
            b.attach(move |_, _: &mut Named| Tag(name, None));
        }
        Scope::child_count(&b.build().cx().create(named()))
    });
    report(
        C,
        "p5a one-closure-expression-three-captures",
        if result.is_err() { "REJECTED" } else { "ACCEPTED" },
        format!("{result:?}"),
    );

    let result = caught(|| {
        let mut b = Builder::new();
        b.attach(|_, _: &mut Named| String::from("mod A's label"));
        b.attach(|_, _: &mut Named| String::from("mod B's label"));
        Scope::child_count(&b.build().cx().create(named()))
    });
    report(
        C,
        "p5b two-mods-same-child-type",
        if result.is_err() { "REJECTED" } else { "ACCEPTED" },
        format!("{result:?}"),
    );

    let result = caught(|| {
        let mut b = Builder::new();
        b.attach(same_sig_a);
        b.attach(same_sig_b);
        Scope::child_count(&b.build().cx().create(named()))
    });
    report(
        C,
        "p5c two-function-items-same-child-type",
        if result.is_err() { "REJECTED" } else { "ACCEPTED" },
        format!("{result:?}"),
    );

    let result = caught(|| {
        let mut b = Builder::new();
        mod_theme::register(&mut b);
        mod_theme::register(&mut b);
        let mut twice = Builder::new();
        for _ in 0..2 {
            twice.attach(|_, n: &mut u32| *n += 1);
        }
        *twice.build().cx().create(0u32)
    });
    report(
        C,
        "p5d same-patch-registration-twice",
        if result.is_err() { "REJECTED" } else { "ACCEPTED" },
        format!("{result:?} (the patch ran this many times)"),
    );

    let result = caught(|| {
        let mut b = Builder::new();
        mod_logger::register(&mut b, None);
        mod_logger::register(&mut b, None);
    });
    report(
        C,
        "p5e same-child-registration-twice",
        if result.is_err() { "REJECTED" } else { "ACCEPTED" },
        format!("{result:?}"),
    );

    // The builder after a rejected registration that the caller caught.
    let mut b = Builder::new();
    b.attach(|_, _: &mut Named| Label("the first".to_string()))
        .on_mut::<Rename>(|_, parent, _, _| parent.name = "renamed-by-first");
    let rejected = caught(std::panic::AssertUnwindSafe(|| {
        b.attach(|_, _: &mut Named| Label("the second".to_string()))
            .on_mut::<Rename>(|_, parent, _, _| parent.name = "renamed-by-second");
    }));
    let again = caught(std::panic::AssertUnwindSafe(|| {
        b.attach(|_, _: &mut Named| Label("the third".to_string()));
    }));
    b.attach(|_, _: &mut Named| Tag("after", None)).on_mut::<Rename>(|_, _, tag, _| tag.0 = "hooked-after");
    let r = b.build();
    let cx = r.cx();
    let mut scope = cx.create(named());
    cx.emit_mut::<Rename>(&mut scope, &mut ());
    let ok = rejected.is_err()
        && again.is_err()
        && Scope::child_count(&scope) == 2
        && scope.name == "renamed-by-first"
        && Scope::child::<Tag>(&scope).is_some_and(|tag| tag.0 == "hooked-after");
    let lines = |message: &Result<(), String>| message.as_ref().err().map(|m| m.matches(".rs:").count()).unwrap_or(0);
    // Both rejections name the same first place: the one of the registration that stands.
    let first_at = |message: &Result<(), String>| {
        let message = message.as_ref().err().cloned().unwrap_or_default();
        message.split("first at ").nth(1).and_then(|rest| rest.split(", again at").next()).unwrap_or("?").to_string()
    };
    report(
        C,
        "p5f builder-after-a-caught-duplicate",
        verdict(ok && lines(&rejected) == 2 && lines(&again) == 2 && first_at(&rejected) == first_at(&again)),
        format!(
            "children {}, parent `{}`, tag `{}`; the second message: {:?}; the third: {:?}",
            Scope::child_count(&scope),
            scope.name,
            Scope::child::<Tag>(&scope).map(|tag| tag.0).unwrap_or("?"),
            rejected.err().unwrap_or_default(),
            again.err().unwrap_or_default()
        ),
    );

    // The pair is (parent, child): the same child type on two parent types is fine.
    let result = caught(|| {
        let mut b = Builder::new();
        b.attach(|_, _: &mut Named| 7u8);
        b.attach(|_, _: &mut Window| 7u8);
        b.attach(|_, _: &mut Named| ());
        b.attach(|_, _: &mut Named| ());
        let r = b.build();
        (Scope::child_count(&r.cx().create(named())), Scope::child_count(&r.cx().create(Window::new("w"))))
    });
    report(
        C,
        "p5g same-child-type-on-two-parents-and-two-unit-mods",
        if result == Ok((1, 1)) { "OK" } else { "DEFECT" },
        format!("{result:?}"),
    );
}

// ------------------------------------------------------------------ p6: hooks
struct Host {
    notes: Vec<String>,
}
struct A1(u32);
struct B1(u32);
struct C1(u32);
struct Zst;

enum Ping {}
impl Event for Ping {
    type Parent = Host;
    type Args<'a> = Vec<String>;
}
enum Poke {}
impl EventMut for Poke {
    type Parent = Host;
    type Args<'a> = Vec<String>;
}
/// One marker that is both kinds of event.
enum Both {}
impl Event for Both {
    type Parent = Host;
    type Args<'a> = Vec<String>;
}
impl EventMut for Both {
    type Parent = Host;
    type Args<'a> = Vec<String>;
}
enum Unheard {}
impl Event for Unheard {
    type Parent = Host;
    type Args<'a> = u32;
}
impl EventMut for Unheard {
    type Parent = Host;
    type Args<'a> = u32;
}

fn host() -> Host {
    Host { notes: Vec::new() }
}

/// Registration order across hooks with a child, hooks of a pure patch, and hooks without a mod.
fn p6a() {
    let mut b = Builder::new();
    b.on::<Ping>(|cx, _, seen| seen.push(format!("bare-0@{}", cx.depth())));
    b.attach(|_, host: &mut Host| host.notes.push("patched".to_string())).on::<Ping>(|_, host, unit, seen| {
        let () = unit;
        seen.push(format!("patch-hook({})", host.notes.len()))
    });
    b.attach(|_, _: &mut Host| A1(10))
        .on::<Ping>(|_, _, a, seen| seen.push(format!("a{}", a.0)))
        .on_mut::<Poke>(|_, _, a, seen| {
            a.0 += 1;
            seen.push(format!("a{}", a.0))
        })
        .on::<Ping>(|_, _, a, seen| seen.push(format!("a-again{}", a.0)));
    b.on::<Ping>(|_, _, seen| seen.push("bare-1".to_string()));
    b.attach(|_, _: &mut Host| ());
    b.attach(|_, _: &mut Host| Zst).on::<Ping>(|_, _, zst, seen| {
        let Zst = zst;
        seen.push("zst".to_string())
    });
    b.attach(|_, _: &mut Host| B1(20))
        .on_mut::<Poke>(|_, host, b, seen| {
            b.0 += 1;
            host.notes.push("poked".to_string());
            seen.push(format!("b{}", b.0))
        })
        .on::<Ping>(|_, _, b, seen| seen.push(format!("b{}", b.0)));
    b.on_mut::<Poke>(|_, host, seen| seen.push(format!("bare-mut({})", host.notes.len())));
    b.attach(|_, _: &mut Host| C1(30))
        .on::<Both>(|_, _, c, seen| seen.push(format!("shared-c{}", c.0)))
        .on_mut::<Both>(|_, _, c, seen| {
            c.0 += 1;
            seen.push(format!("exclusive-c{}", c.0))
        });
    let r = b.build();
    let cx = r.cx();
    let mut scope = cx.create(host());
    let mut seen = Vec::new();
    cx.emit::<Ping>(&scope, &mut seen);
    let ping = std::mem::take(&mut seen);
    cx.emit_mut::<Poke>(&mut scope, &mut seen);
    let poke = std::mem::take(&mut seen);
    cx.emit::<Both>(&scope, &mut seen);
    cx.emit_mut::<Both>(&mut scope, &mut seen);
    let both = std::mem::take(&mut seen);
    let ok = ping == ["bare-0@1", "patch-hook(1)", "a10", "a-again10", "bare-1", "zst", "b20"]
        && poke == ["a11", "b21", "bare-mut(2)"]
        && both == ["shared-c30", "exclusive-c31"]
        && Scope::child_count(&scope) == 4
        && Scope::child::<Zst>(&scope).is_some();
    report(
        C,
        "p6a hook-order-and-kinds",
        verdict(ok),
        format!("Ping {ping:?}; Poke {poke:?}; Both {both:?}; children {}", Scope::child_count(&scope)),
    );
}

/// A hook panics in the middle of a dispatch.
fn p6b() {
    let log = new_log();
    let fail = Arc::new(AtomicBool::new(true));
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, _: &mut Host| First(Noisy::new("first", &log))
    })
    .on::<Ping>(|_, _, _, seen| seen.push("first".to_string()))
    .on_mut::<Poke>(|_, host, _, seen| {
        host.notes.push("first".to_string());
        seen.push("first".to_string())
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut Host| Second(Noisy::new("second", &log))
    })
    .on::<Ping>({
        let fail = fail.clone();
        move |_, _, _, seen| {
            if fail.load(Relaxed) {
                panic!("the second hook panics");
            }
            seen.push("second".to_string())
        }
    })
    .on_mut::<Poke>({
        let fail = fail.clone();
        move |_, host, _, seen| {
            host.notes.push("second-before".to_string());
            if fail.load(Relaxed) {
                panic!("the second hook panics");
            }
            seen.push("second".to_string())
        }
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut Host| Third(Noisy::new("third", &log))
    })
    .on::<Ping>(|_, _, _, seen| seen.push("third".to_string()))
    .on_mut::<Poke>(|_, host, _, seen| {
        host.notes.push("third".to_string());
        seen.push("third".to_string())
    });
    let r = b.build();
    let cx = r.cx();
    let before = live();
    let mut scope = cx.create(host());
    let mut seen = Vec::new();
    let shared = caught(std::panic::AssertUnwindSafe(|| cx.emit::<Ping>(&scope, &mut seen)));
    let after_shared = std::mem::take(&mut seen);
    let exclusive = caught(std::panic::AssertUnwindSafe(|| cx.emit_mut::<Poke>(&mut scope, &mut seen)));
    let after_exclusive = std::mem::take(&mut seen);
    let notes_after_panic = scope.notes.clone();
    // a thousand more, then the scope is used again
    for _ in 0..1000 {
        let _ = caught(std::panic::AssertUnwindSafe(|| cx.emit_mut::<Poke>(&mut scope, &mut seen)));
    }
    seen.clear();
    scope.notes.clear();
    fail.store(false, Relaxed);
    cx.emit::<Ping>(&scope, &mut seen);
    cx.emit_mut::<Poke>(&mut scope, &mut seen);
    let children = Scope::child_count(&scope);
    let notes = scope.notes.clone();
    drop(scope);
    let order = take(&log);
    let ok = shared.is_err()
        && exclusive.is_err()
        && after_shared == ["first"]
        && after_exclusive == ["first"]
        && notes_after_panic == ["first", "second-before"]
        && seen == ["first", "second", "third", "first", "second", "third"]
        && notes == ["first", "second-before", "third"]
        && children == 3
        && order == ["third", "second", "first"]
        && live() == before;
    report(
        C,
        "p6b hook-panics-mid-dispatch",
        verdict(ok),
        format!(
            "shared: ran {after_shared:?} then panicked; exclusive: ran {after_exclusive:?}, parent notes {notes_after_panic:?} (the panicking hook's half-done change stays); after 1002 panics the same scope emits {seen:?}, has {children} children, drops {order:?}"
        ),
    );
}

/// Emits with the context of another registry.
fn p6c() {
    let with = |prefix: &'static str, extra_first: bool| {
        let mut b = Builder::new();
        if extra_first {
            b.attach(|_, _: &mut Host| C1(0)).on::<Ping>(move |_, _, _, seen| seen.push(format!("{prefix}:c")));
        }
        b.attach(|_, _: &mut Host| A1(1)).on::<Ping>(move |_, _, a, seen| seen.push(format!("{prefix}:a{}", a.0)));
        b.on::<Ping>(move |_, _, seen| seen.push(format!("{prefix}:bare")));
        b.build()
    };
    let (ra, rb, rc) = (with("A", false), with("B", false), with("C", true));
    let empty = Builder::new().build();
    let scope = ra.cx().create(host());
    let mut seen = Vec::new();
    rb.cx().emit::<Ping>(&scope, &mut seen);
    let silent = std::mem::take(&mut seen);
    report(
        C,
        "p6c-1 emit-with-the-Cx-of-another-registry (same children)",
        if silent == ["B:a1", "B:bare"] { "HOLE" } else { "OK" },
        format!(
            "a scope created through registry A, emitted with B's Cx, ran {silent:?}: the other registry's hooks, silently"
        ),
    );
    let differs = caught(std::panic::AssertUnwindSafe(|| rc.cx().emit::<Ping>(&scope, &mut seen)));
    let ran_before = std::mem::take(&mut seen);
    report(
        C,
        "p6c-2 emit-with-the-Cx-of-another-registry (children differ)",
        verdict(differs.is_err()),
        format!("hooks that ran before the panic: {ran_before:?}; panic: {:?}", differs.err().unwrap_or_default()),
    );
    let bare_scope = empty.cx().create(host());
    let missing = caught(std::panic::AssertUnwindSafe(|| ra.cx().emit::<Ping>(&bare_scope, &mut seen)));
    report(
        C,
        "p6c-3 scope-without-children-emitted-through-a-registry-with-hooks",
        verdict(missing.is_err()),
        format!("panic: {:?}", missing.err().unwrap_or_default()),
    );
    // A scope outlives its registry and is then used with another one.
    let orphan = {
        let short = with("short", false);
        short.cx().create(host())
    };
    seen.clear();
    ra.cx().emit::<Ping>(&orphan, &mut seen);
    report(
        C,
        "p6c-4 scope-outlives-its-registry",
        "NOTE",
        format!(
            "the scope has {} child after its registry was dropped; with A's Cx it runs {seen:?}",
            Scope::child_count(&orphan)
        ),
    );
}

/// Events nobody hooks and types nobody mods: nothing happens and nothing is allocated.
struct Unmodded(#[allow(dead_code)] u64);

fn p6d() {
    let mut b = Builder::new();
    mod_theme::register(&mut b);
    mod_logger::register(&mut b, None);
    mod_statusbar::register(&mut b, None);
    mod_clock::register(&mut b, None);
    b.attach(|_, _: &mut Host| A1(1));
    let r = b.build();
    let cx = r.cx();
    let (scope, create, _) = counted(|| cx.create(Unmodded(7)));
    let children = Scope::child_count(&scope);
    let (_, dropped, _) = counted(|| drop(scope));
    let mut host_scope = cx.create(host());
    let mut heard = 0;
    let (_, emitted, _) = counted(|| {
        cx.emit::<Unheard>(&host_scope, &mut heard);
        cx.emit_mut::<Unheard>(&mut host_scope, &mut heard);
    });
    let ok = create.allocs == 0 && dropped.frees == 0 && children == 0 && emitted.allocs == 0 && heard == 0;
    report(
        C,
        "p6d unused-costs-no-allocation",
        verdict(ok),
        format!(
            "create+drop of an unmodded type: {} allocations, {} frees; two emits nobody hooks: {} allocations; Scope<Unmodded> is {} bytes for a parent of {}",
            create.allocs,
            dropped.frees,
            emitted.allocs,
            size_of::<Scope<Unmodded>>(),
            size_of::<Unmodded>()
        ),
    );
}

/// A hook that creates, uses and drops scopes of its own parent type through its Cx.
struct Tree {
    made: Rc<Cell<u32>>,
    dropped: Rc<Cell<u32>>,
}
impl Drop for Tree {
    fn drop(&mut self) {
        self.dropped.set(self.dropped.get() + 1);
    }
}
struct Leaf(u32);
enum Grow {}
impl Event for Grow {
    type Parent = Tree;
    type Args<'a> = (u32, Vec<u32>);
}

fn tree(made: &Rc<Cell<u32>>, dropped: &Rc<Cell<u32>>) -> Tree {
    made.set(made.get() + 1);
    Tree { made: made.clone(), dropped: dropped.clone() }
}

/// Every `Tree` gets a `Leaf` that knows the depth its constructor ran at. The hook of `Grow`
/// creates another tree through its Cx, emits `Grow` on it and drops it.
fn tree_registry(forever: bool) -> Registry {
    let mut b = Builder::new();
    b.attach(|cx, _: &mut Tree| Leaf(cx.depth())).on::<Grow>(move |cx, tree, leaf, (left, depths)| {
        depths.push(leaf.0);
        if forever || *left > 0 {
            let inner = cx.create(self::tree(&tree.made, &tree.dropped));
            let mut below = (left.saturating_sub(1), std::mem::take(depths));
            cx.emit::<Grow>(&inner, &mut below);
            *depths = below.1;
        }
    });
    b.build()
}

fn p6e() {
    let (made, dropped) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let r = tree_registry(false);
    let cx = r.cx();
    let root = cx.create(tree(&made, &dropped));
    let mut args = (5, Vec::new());
    cx.emit::<Grow>(&root, &mut args);
    let ok = args.1 == [1, 2, 3, 4, 5, 6] && made.get() == 6 && dropped.get() == 5;
    report(
        C,
        "p6e hook-creates-and-drops-scopes-of-its-own-parent-type",
        verdict(ok),
        format!(
            "5 rounds of create+emit inside a hook: the constructors ran at depths {:?}; {} trees made, {} dropped inside the hooks",
            args.1,
            made.get(),
            dropped.get()
        ),
    );
    drop(root);

    let (made, dropped) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let r = tree_registry(true);
    let cx = r.cx();
    let root = cx.create(tree(&made, &dropped));
    let mut args = (0, Vec::new());
    let result = caught(std::panic::AssertUnwindSafe(|| cx.emit::<Grow>(&root, &mut args)));
    let message = result.err().unwrap_or_default();
    let ok = message.contains("inside 64 nested creates and emits") && made.get() == dropped.get() + 1;
    report(
        C,
        "p6f hook-that-always-nests-ends-at-max_depth",
        verdict(ok),
        format!(
            "{} trees made, {} dropped by the unwind, the root is still alive; panic: {message:?}",
            made.get(),
            dropped.get()
        ),
    );
    // the root scope is still usable after the unwind
    let children = Scope::child_count(&root);
    drop(root);
    report(
        C,
        "p6g scope-usable-after-the-depth-panic",
        verdict(children == 1 && made.get() == dropped.get()),
        format!("children {children}; made {} dropped {}", made.get(), dropped.get()),
    );
}

/// Emitting while a constructor runs: only on other scopes, which are complete.
struct Wiz {
    level: u32,
    heard: Vec<String>,
}
struct Greeter(u32);
enum Hello {}
impl EventMut for Hello {
    type Parent = Wiz;
    type Args<'a> = Vec<String>;
}

fn p6j() {
    let mut b = Builder::new();
    b.attach(|cx, wiz: &mut Wiz| {
        if wiz.level > 0 {
            // `wiz` is `&mut Wiz`: the scope that is being built is not reachable, so there is
            // nothing to emit on but scopes this constructor creates itself.
            let mut inner = cx.create(Wiz { level: wiz.level - 1, heard: Vec::new() });
            let mut seen = std::mem::take(&mut inner.heard);
            cx.emit_mut::<Hello>(&mut inner, &mut seen);
            wiz.heard = seen;
        }
        Greeter(wiz.level)
    })
    .on_mut::<Hello>(|cx, wiz, greeter, seen| {
        seen.push(format!("level {} greeter {} at depth {}", wiz.level, greeter.0, cx.depth()))
    });
    let r = b.build();
    let root = r.cx().create(Wiz { level: 2, heard: Vec::new() });
    let ok = root.heard == ["level 0 greeter 0 at depth 3", "level 1 greeter 1 at depth 2"];
    report(
        C,
        "p6j emit-during-a-constructor (on scopes the constructor created)",
        verdict(ok),
        format!("{:?}", root.heard),
    );
}

/// A hook that reaches the scope that is calling it, through shared ownership the app set up.
struct Looped {
    me: Weak<RefCell<Scope<Looped>>>,
}
enum Walk {}
impl Event for Walk {
    type Parent = Looped;
    type Args<'a> = u32;
}
enum Shake {}
impl EventMut for Shake {
    type Parent = Looped;
    type Args<'a> = u32;
}

fn p6h() {
    let mut b = Builder::new();
    b.on::<Walk>(|cx, looped, count| {
        *count += 1;
        let me = looped.me.upgrade().expect("the scope is alive");
        cx.emit::<Walk>(&me.borrow(), count);
    });
    b.on_mut::<Shake>(|cx, looped, count| {
        *count += 1;
        let me = looped.me.upgrade().expect("the scope is alive");
        cx.emit_mut::<Shake>(&mut me.borrow_mut(), count);
    });
    let r = b.build();
    let cx = r.cx();
    let cell = Rc::new_cyclic(|me| RefCell::new(cx.create(Looped { me: me.clone() })));
    let mut count = 0;
    let shared = caught(std::panic::AssertUnwindSafe(|| cx.emit::<Walk>(&cell.borrow(), &mut count)));
    let shared_count = count;
    count = 0;
    let exclusive = caught(std::panic::AssertUnwindSafe(|| cx.emit_mut::<Shake>(&mut cell.borrow_mut(), &mut count)));
    report(
        C,
        "p6h hook-re-enters-its-own-scope-through-Rc<RefCell>",
        "NOTE",
        format!(
            "shared: the hook emitted on its own scope {shared_count} times, then {:?}; exclusive: after {count} hook the RefCell refused: {:?}",
            shared.err().unwrap_or_default(),
            exclusive.err().unwrap_or_default()
        ),
    );
}

/// 10,000 hooks on one event.
fn p6i() {
    use std::time::Instant;
    for (name, with_child) in [("without a child", false), ("of one mod with a child", true)] {
        let mut per_hook = Vec::new();
        for count in [1250usize, 10_000] {
            let start = Instant::now();
            let mut b = Builder::new();
            if with_child {
                let mut attached = b.attach(|_, _: &mut Host| A1(1));
                for _ in 0..count {
                    attached = attached.on::<Unheard>(|_, _, a, sum| *sum += a.0);
                }
            } else {
                for _ in 0..count {
                    b.on::<Unheard>(|_, _, sum| *sum += 1);
                }
            }
            let r = b.build();
            let registered = start.elapsed();
            let cx = r.cx();
            let scope = cx.create(host());
            let mut best = u128::MAX;
            let mut sum = 0;
            for _ in 0..200 {
                sum = 0;
                let start = Instant::now();
                cx.emit::<Unheard>(&scope, &mut sum);
                best = best.min(start.elapsed().as_nanos());
            }
            assert_eq!(sum as usize, count);
            per_hook.push((count, registered.as_nanos() as f64 / count as f64, best as f64 / count as f64));
        }
        let growth = per_hook[1].2 / per_hook[0].2;
        report(
            C,
            &format!("p6i 10,000-hooks-on-one-event ({name})"),
            verdict(growth < 3.0),
            format!(
                "ns per hook at {} hooks: register {:.0}, emit {:.2}; at {}: register {:.0}, emit {:.2} (x{growth:.2} per hook)",
                per_hook[0].0, per_hook[0].1, per_hook[0].2, per_hook[1].0, per_hook[1].1, per_hook[1].2
            ),
        );
    }
}

// ------------------------------------------------------------------ p7: access
/// A parent with methods named like the functions of a scope.
struct Shadowed;
impl Shadowed {
    fn child_count(&self) -> usize {
        4242
    }
    fn into_parent(&self) -> &'static str {
        "the parent's own into_parent"
    }
}

fn p7() {
    let log = new_log();
    let mut b = Builder::new();
    mod_theme::register(&mut b);
    mod_logger::register(&mut b, None);
    mod_statusbar::register(&mut b, None);
    mod_clock::register(&mut b, None);
    b.attach(|_, _: &mut Window| Zst);
    b.attach({
        let log = log.clone();
        move |_, _: &mut Window| First(Noisy::new("noisy child", &log))
    });
    let r = b.build();
    let cx = r.cx();
    let mut window = cx.create(Window::new("main"));
    window.resize(cx, 320, 200);
    let logger = Scope::child::<Logger>(&window).map(|logger| logger.resizes);
    let zst = size_of::<Zst>() == 0 && Scope::child::<Zst>(&window).is_some();
    let clock_here = Scope::child::<Clock>(&window).is_some();
    let clock_below =
        Scope::child::<Scope<StatusBar>>(&window).is_some_and(|bar| Scope::child::<Clock>(&bar).is_some());
    Scope::child_mut::<Logger>(&mut window).expect("the logger").resizes += 10;
    let (parent, mut children) = Scope::parts(&mut window);
    let logger_mut = children.get_mut::<Logger>().expect("the logger");
    parent.title = format!("{}+{}", parent.title, logger_mut.resizes);
    logger_mut.resizes = 0;
    let parts_len = children.len();
    let render = window.render(cx);
    let before = live();
    let plain: Window = Scope::into_parent(window);
    let order = take(&log);
    let empty = Builder::new().build();
    let bare = empty.cx().create(plain).render(empty.cx());
    let ok = logger == Some(1)
        && zst
        && !clock_here
        && clock_below
        && parts_len == 4
        && render == "main+11 320x200 dark resizes=0 status[clock]"
        && order == ["noisy child"]
        && live() == before - 1
        && bare == "main+11 320x200 dark";
    report(
        C,
        "p7a access",
        verdict(ok),
        format!(
            "child::<Logger>() {logger:?}; zero-sized child found: {zst}; clock on the window: {clock_here}, on the status bar: {clock_below}; parts().len() {parts_len}; render `{render}`; into_parent dropped {order:?}; the plain window in a scope without mods renders `{bare}`"
        ),
    );

    // In research/attach this was a NOTE: the scope's methods hid the parent's. Decision 2 turns
    // it into a guarantee, so it has a verdict here.
    let mut b = Builder::new();
    b.attach(|_, _: &mut Shadowed| 7u8);
    let r = b.build();
    let scope = r.cx().create(Shadowed);
    let through_scope = (scope.child_count(), scope.into_parent());
    let of_scope = Scope::child_count(&scope);
    let ok = through_scope == (4242, "the parent's own into_parent") && of_scope == 1;
    report(
        C,
        "p7b scope-has-no-methods-that-shadow-the-parent's",
        verdict(ok),
        format!(
            "a parent with its own `child_count` (4242) and `into_parent`: `scope.child_count()` is {}, `scope.into_parent()` is `{}`; `Scope::child_count(&scope)` is {of_scope}",
            through_scope.0, through_scope.1
        ),
    );
}

// ------------------------------------------------------------------ p8: what is stored, exactly
fn p8() {
    let mut b = Builder::new();
    let (_, registration, sizes) = counted(|| {
        mod_theme::register(&mut b);
        mod_logger::register(&mut b, None);
        mod_statusbar::register(&mut b, None);
        mod_clock::register(&mut b, None);
    });
    let (r, built, _) = counted(|| b.build());
    let cx = r.cx();
    let window = Window::new("main");
    let (scope, create, create_sizes) = counted(|| cx.create(window));
    let (_, dropped, _) = counted(|| drop(scope));
    let ok = create.allocs == 5 && create.bytes == 229 && dropped.frees == 6 && create_sizes == [32, 5, 96, 32, 64];
    report(
        C,
        "p8a m4-allocations",
        verdict(ok),
        format!(
            "create: {} allocations of {create_sizes:?} = {} bytes; drop: {} frees (one is the title); registering the four mods: {} allocations, {} bytes (first sizes {sizes:?}), build() {} allocations and {} frees",
            create.allocs,
            create.bytes,
            dropped.frees,
            registration.allocs,
            registration.bytes,
            built.allocs,
            built.frees
        ),
    );

    let mut b = Builder::new();
    b.attach(|_, _: &mut Host| Zst);
    b.attach(|_, host: &mut Host| (!host.notes.is_empty()).then(|| A1(1)));
    b.attach(|_, _: &mut Host| ());
    let r = b.build();
    let (scope, create, sizes) = counted(|| r.cx().create(host()));
    report(
        C,
        "p8b zero-sized-and-None-children-are-allocated",
        "NOTE",
        format!(
            "a zero-sized child, an `Option` child that is `None` and a patch: {} allocations of {sizes:?} bytes, {} children",
            create.allocs,
            Scope::child_count(&scope)
        ),
    );
    println!(
        "PROBE {C} sizes: Scope<Window> {} (Window {}), Scope<u8> {}, Scope<()> {}, Registry {}, Cx {}, Builder {}",
        size_of::<Scope<Window>>(),
        size_of::<Window>(),
        size_of::<Scope<u8>>(),
        size_of::<Scope<()>>(),
        size_of::<Registry>(),
        size_of::<Cx<'_>>(),
        size_of::<Builder>()
    );
}

/// Registries come and go without leaving anything behind.
fn p8c() {
    let round = || {
        let mut b = Builder::new();
        mod_theme::register(&mut b);
        mod_logger::register(&mut b, None);
        mod_statusbar::register(&mut b, None);
        mod_clock::register(&mut b, None);
        b.on::<Ping>(|_, _, seen| seen.push(String::new()));
        let r = b.build();
        let cx = r.cx();
        let mut window = cx.create(Window::new("w"));
        window.resize(cx, 1, 2);
        window.render(cx).len()
    };
    round();
    let (_, during, _) = counted(|| {
        for _ in 0..100 {
            round();
        }
    });
    report(
        C,
        "p8c registries-leak-nothing",
        verdict(during.allocs == during.frees),
        format!(
            "100 times register, build, create, use, drop: {} allocations, {} reallocations, {} frees",
            during.allocs, during.reallocs, during.frees
        ),
    );
}

// ------------------------------------------------------------------ p10: what a mod author has to write
/// Compiles or not; the forms a registration can take. The only annotation is the parent type of
/// a constructor, as a parameter type or as the first type argument of `attach`.
mod forms {
    use di::{Builder, Cx, Event, EventMut};

    pub struct Doc {
        pub text: String,
        pub edits: u32,
    }
    pub struct Stats {
        pub edits: u32,
    }
    pub struct Lines(pub usize);

    /// Arguments that lend a buffer.
    pub enum Print {}
    impl Event for Print {
        type Parent = Doc;
        type Args<'a> = &'a mut String;
    }
    /// Arguments that lend two things and collect a result.
    pub struct Query<'a> {
        pub needle: &'a str,
        pub hits: &'a mut Vec<usize>,
    }
    pub enum Search {}
    impl Event for Search {
        type Parent = Doc;
        type Args<'a> = Query<'a>;
    }
    pub enum Edited {}
    impl EventMut for Edited {
        type Parent = Doc;
        type Args<'a> = (usize, &'a str);
    }
    /// No arguments at all.
    pub enum Saved {}
    impl EventMut for Saved {
        type Parent = Doc;
        type Args<'a> = ();
    }

    fn count_lines(_: Cx<'_>, doc: &mut Doc) -> Lines {
        Lines(doc.text.lines().count())
    }
    fn recount(_: Cx<'_>, doc: &mut Doc, lines: &mut Lines, _: &mut (usize, &str)) {
        lines.0 = doc.text.lines().count();
    }
    impl Stats {
        fn on_edited(_: Cx<'_>, _: &mut Doc, stats: &mut Stats, _: &mut (usize, &str)) {
            stats.edits += 1;
        }
    }

    pub fn register(builder: &mut Builder) {
        // the parent type on the parameter
        builder.attach(|_, doc: &mut Doc| doc.text.push('\n'));
        // the parent type as a type argument of `attach` instead
        builder.attach::<Doc, _, _>(|_, doc| doc.edits = 0);
        // a child with hooks of four events; nothing is annotated in the hooks
        builder
            .attach(|_, _: &mut Doc| Stats { edits: 0 })
            .on_mut::<Edited>(|_, doc, stats, (at, text)| {
                doc.text.insert_str(*at, text);
                stats.edits += 1;
            })
            .on_mut::<Edited>(Stats::on_edited)
            .on_mut::<Saved>(|_, doc, stats, ()| doc.edits = stats.edits)
            .on::<Print>(|_, doc, stats, out| out.push_str(&format!("{} bytes, {} edits", doc.text.len(), stats.edits)))
            .on::<Search>(|_, doc, _, query| query.hits.extend(doc.text.match_indices(query.needle).map(|(at, _)| at)));
        // functions instead of closures
        builder.attach(count_lines).on_mut::<Edited>(recount);
        // hooks without a child; a closure that captures
        let prefix = String::from("doc: ");
        builder.on::<Print>(move |cx, doc, out| {
            out.insert_str(0, &format!("{prefix}[depth {}] {} ", cx.depth(), doc.text.len()))
        });
        builder.on_mut::<Saved>(|_, doc, ()| doc.text.truncate(doc.text.trim_end().len()));
    }
}

fn p10() {
    use forms::*;
    let mut b = Builder::new();
    register(&mut b);
    let r = b.build();
    let cx = r.cx();
    let mut doc = cx.create(Doc { text: "one two".to_string(), edits: 7 });
    cx.emit_mut::<Edited>(&mut doc, &mut (3, " and"));
    let mut hits = Vec::new();
    cx.emit::<Search>(&doc, &mut Query { needle: "o", hits: &mut hits });
    cx.emit_mut::<Saved>(&mut doc, &mut ());
    let mut out = String::new();
    // An event whose arguments are a `&mut` needs `&mut &mut` at the emit.
    cx.emit::<Print>(&doc, &mut &mut out);
    let ok = doc.text == "one and two"
        && hits == [0, 10]
        && doc.edits == 2
        && Scope::child::<Lines>(&doc).is_some_and(|lines| lines.0 == 1)
        && out == "doc: [depth 1] 11 11 bytes, 2 edits";
    report(
        C,
        "p10 registration-forms-infer",
        verdict(ok),
        format!(
            "text {:?}, hits {hits:?}, edits {}, lines {:?}, print {out:?}",
            doc.text,
            doc.edits,
            Scope::child::<Lines>(&doc).map(|lines| lines.0)
        ),
    );
}

// ------------------------------------------------------------------ p9: the scenario
fn p9() {
    let log = editor_core::Log::new();
    let mut b = Builder::new();
    mod_theme::register(&mut b);
    mod_logger::register(&mut b, Some(log.clone()));
    mod_statusbar::register(&mut b, Some(log.clone()));
    mod_clock::register(&mut b, Some(log.clone()));
    let r = b.build();
    let cx = r.cx();
    let mut window = editor_core::open_window(cx, "main");
    window.record_drop(log.clone());
    let first = window.render(cx);
    window.resize(cx, 1024, 768);
    window.resize(cx, 640, 480);
    let second = window.render(cx);
    drop(window);
    let drops = log.take();
    let ok = first == "main 800x600 dark resizes=0 status[clock]"
        && second == "main 640x480 dark resizes=2 status[clock]"
        && drops == ["clock dropped", "statusbar dropped", "logger: closed after 2 resizes", "window dropped"];
    report(C, "p9 scenario", verdict(ok), format!("`{first}`; `{second}`; {drops:?}"));
}

// ------------------------------------------------------------------ probes that end the process
/// Two children of one scope panic in their destructors: the second panic is raised while the
/// first one unwinds.
fn double_bomb() {
    let log = new_log();
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| First(Noisy::bomb("first-bomb", &log))
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| Second(Noisy::new("second", &log))
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| Third(Noisy::bomb("third-bomb", &log))
    });
    let r = b.build();
    let scope = r.cx().create(P(Noisy::new("parent", &log)));
    println!("PROBE {C} double-bomb: dropping a scope whose first and third child panic in Drop...");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(scope)));
    println!("PROBE {C} double-bomb RETURNED: {:?}; drops {:?}", result.is_err(), take(&log));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {
            p9();
            p1();
            p1c();
            p1d();
            p2();
            p2c();
            p2d();
            p3();
            p4();
            p5();
            p6a();
            p6b();
            p6c();
            p6d();
            p6e();
            p6j();
            p6h();
            p6i();
            p7();
            p8();
            p8c();
            p10();
        }
        Some("double-bomb") => double_bomb(),
        Some(other) => panic!("unknown probe {other}"),
    }
}
