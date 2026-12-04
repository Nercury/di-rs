//! The section "Not checked" of the crate docs, statement by statement: each test shows that
//! the thing is indeed not checked, and that it behaves as the docs say it does.

mod support;

use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};

use di::{Builder, Event, EventMut, Registry, Scope};
use support::{Noisy, Trace, panic_of};

// ---------------------------------------------------------------------------------------------
// "The depth guard counts along a Cx. A constructor that gets hold of the Registry itself
// (through a handle it captured or a static) and starts again from Registry::cx ... counts
// from zero again."

struct Spiral {
    left: u32,
    restart: bool,
}

static DEEPEST: AtomicU32 = AtomicU32::new(0);

static SPIRALS: LazyLock<Registry> = LazyLock::new(|| {
    let mut builder = Builder::new();
    builder.max_depth(2);
    builder.attach(|cx, spiral: &mut Spiral| {
        DEEPEST.fetch_max(cx.depth(), Ordering::Relaxed);
        let next = Spiral {
            left: spiral.left.saturating_sub(1),
            restart: spiral.restart,
        };
        // The context it was given, or one taken from the registry again.
        let cx = if spiral.restart { SPIRALS.cx() } else { cx };
        (spiral.left > 0).then(|| cx.create(next))
    });
    builder.build()
});

#[test]
fn depth_guard_counts_along_a_cx_and_restarts_from_registry_cx() {
    let cx = SPIRALS.cx();
    // Along the context: the limit of 2 holds.
    let along = panic_of(|| {
        cx.create(Spiral {
            left: 2,
            restart: false,
        })
    });
    assert!(along.expect("the limit").0.contains("inside 2 nested"));

    // From the registry again at every level: fifty levels, and every one counts as the first.
    DEEPEST.store(0, Ordering::Relaxed);
    let scope = cx.create(Spiral {
        left: 50,
        restart: true,
    });
    assert_eq!(DEEPEST.load(Ordering::Relaxed), 1);
    let mut depth = 0;
    let mut inner = Scope::child::<Option<Scope<Spiral>>>(&scope);
    while let Some(Some(next)) = inner {
        depth += 1;
        inner = Scope::child::<Option<Scope<Spiral>>>(next);
    }
    assert_eq!(depth, 50);
}

// ---------------------------------------------------------------------------------------------
// "How deep a scope owns. The limit bounds creates and emits that run inside each other, not
// the depth of what a scope owns. A loop that creates a parent which carries the scope created
// before it builds scopes inside scopes to any depth with no create nested in another."
// (What dropping them takes on the stack: src/bin/stack.rs.)

struct Layer(Option<Box<Scope<Layer>>>);

#[test]
fn owning_depth_is_not_bounded_by_the_limit() {
    let work = || {
        let mut builder = Builder::new();
        builder.max_depth(1);
        builder.attach(|cx, _: &mut Layer| cx.depth());
        let registry = builder.build();
        let cx = registry.cx();
        let mut scope = cx.create(Layer(None));
        for _ in 0..2000 {
            scope = cx.create(Layer(Some(Box::new(scope))));
        }
        let mut depth = 0;
        let mut layer = &scope;
        while let Some(inner) = &layer.0 {
            // Every one was created at the top: its mod saw depth 1.
            assert_eq!(Scope::child::<u32>(layer), Some(&1));
            depth += 1;
            layer = inner;
        }
        assert_eq!(depth, 2000);
        // Dropping recurses once per level; this thread has the stack for it.
        drop(scope);
    };
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(work)
        .unwrap()
        .join()
        .unwrap();
}

// ---------------------------------------------------------------------------------------------
// "Which registry a scope came from. Cx::emit takes the hooks from the registry of the context.
// On a scope that another registry created it panics as soon as a hook's child is not where
// the context's registry attaches it; if both registries attach the same child types in the
// same order, the hooks of the context's registry run. A scope does not need its registry to
// stay alive, and what it is used with afterwards is not checked either."

struct Host(#[allow(dead_code)] Noisy);
struct X(&'static str);
struct Y;

enum Tell {}
impl Event for Tell {
    type Parent = Host;
    type Args<'a> = Vec<String>;
}

enum TellMut {}
impl EventMut for TellMut {
    type Parent = Host;
    type Args<'a> = Vec<String>;
}

#[test]
fn which_registry_a_scope_came_from_is_not_checked() {
    let trace = Trace::default();
    let host = || Host(Noisy("host", trace.clone()));

    // The registry of the scopes: an `X`.
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Host| X("from a"));
    let a = builder.build();

    // Same child type in the same place, other hooks: they run, on the child of the scope.
    let mut builder = Builder::new();
    builder
        .attach(|_, _: &mut Host| X("from b"))
        .on::<Tell>(|_, _, x, out| out.push(format!("b's hook on x {}", x.0)))
        .on_mut::<TellMut>(|_, _, x, out| out.push(format!("b's hook on x {}", x.0)));
    let b = builder.build();

    // A hook without a child, then one whose child is an `X` in slot 0, then one whose child is
    // a `Y` in slot 1, which the scopes of `a` do not have.
    let mut builder = Builder::new();
    builder.on::<Tell>(|_, _, out| out.push("c's free hook".into()));
    builder.on_mut::<TellMut>(|_, _, out| out.push("c's free hook".into()));
    builder
        .attach(|_, _: &mut Host| X("from c"))
        .on::<Tell>(|_, _, x, out| out.push(format!("c's hook on x {}", x.0)))
        .on_mut::<TellMut>(|_, _, x, out| out.push(format!("c's hook on x {}", x.0)));
    builder
        .attach(|_, _: &mut Host| Y)
        .on::<Tell>(|_, _, _, out| out.push("c's hook on y".into()))
        .on_mut::<TellMut>(|_, _, _, out| out.push("c's hook on y".into()));
    let c = builder.build();

    // Another type in slot 0.
    let mut builder = Builder::new();
    builder
        .attach(|_, _: &mut Host| Y)
        .on::<Tell>(|_, _, _, out| out.push("d's hook on y".into()))
        .on_mut::<TellMut>(|_, _, _, out| out.push("d's hook on y".into()));
    let d = builder.build();

    let mut scope = a.cx().create(host());

    let mut out = Vec::new();
    b.cx().emit::<Tell>(&scope, &mut out);
    b.cx().emit_mut::<TellMut>(&mut scope, &mut out);
    assert_eq!(out, ["b's hook on x from a", "b's hook on x from a"]);

    let mut out = Vec::new();
    let (message, _) = panic_of(|| c.cx().emit::<Tell>(&scope, &mut out)).expect("a panic");
    assert_eq!(
        message,
        "di: this scope of `not_checked::Host` has no `not_checked::Y` where the registry of \
         this Cx attaches one; the scope was created through another registry"
    );
    assert_eq!(out, ["c's free hook", "c's hook on x from a"], "as soon as");
    let mut out = Vec::new();
    assert!(panic_of(|| c.cx().emit_mut::<TellMut>(&mut scope, &mut out)).is_some());
    assert_eq!(out, ["c's free hook", "c's hook on x from a"]);

    let mut out = Vec::new();
    let (message, _) = panic_of(|| d.cx().emit::<Tell>(&scope, &mut out)).expect("a panic");
    assert!(message.contains("created through another registry"));
    assert!(panic_of(|| d.cx().emit_mut::<TellMut>(&mut scope, &mut out)).is_some());
    assert!(out.is_empty());

    // The scope is whole after those panics, and outlives every registry.
    drop((a, b, c, d));
    assert_eq!(Scope::child::<X>(&scope).map(|x| x.0), Some("from a"));
    assert_eq!(Scope::child_count(&scope), 1);
    assert!(trace.take().is_empty());
    drop(scope);
    assert_eq!(trace.take(), ["drop host"]);
}

// ---------------------------------------------------------------------------------------------
// "What is done to the parent through &mut P. Whoever holds the scope, through DerefMut, and
// every constructor and every hook of an exclusive event ... can replace the whole parent
// (*parent = other, mem::swap). The children that were built for the old parent stay. A write
// to a field of the parent emits nothing."

struct Doc {
    name: &'static str,
}
struct BuiltFor(&'static str);

enum Renamed {}
impl EventMut for Renamed {
    type Parent = Doc;
    type Args<'a> = u32;
}

#[test]
fn the_parent_can_be_replaced_and_the_children_stay() {
    let mut builder = Builder::new();
    builder
        .attach(|_, doc: &mut Doc| BuiltFor(doc.name))
        .on_mut::<Renamed>(|_, doc, _, calls| {
            *calls += 1;
            // A hook of an exclusive event replaces the whole parent.
            *doc = Doc { name: "by a hook" };
        });
    // A constructor replaces the whole parent.
    builder.attach(|_, doc: &mut Doc| {
        if doc.name == "replace me" {
            *doc = Doc {
                name: "by a constructor",
            };
        }
    });
    let registry = builder.build();
    let cx = registry.cx();

    let mut one = cx.create(Doc { name: "one" });
    let mut two = cx.create(Doc { name: "two" });
    // Through `DerefMut`.
    *one = Doc { name: "other" };
    assert_eq!(one.name, "other");
    assert_eq!(Scope::child::<BuiltFor>(&one).map(|b| b.0), Some("one"));
    std::mem::swap(&mut *one, &mut *two);
    assert_eq!((one.name, two.name), ("two", "other"));
    assert_eq!(Scope::child::<BuiltFor>(&one).map(|b| b.0), Some("one"));
    assert_eq!(Scope::child::<BuiltFor>(&two).map(|b| b.0), Some("two"));

    // A write to a field emits nothing: the hook of `Renamed` has not run.
    one.name = "written";
    let mut calls = 0;
    assert_eq!(calls, 0);
    cx.emit_mut::<Renamed>(&mut one, &mut calls);
    assert_eq!((calls, one.name), (1, "by a hook"));

    let replaced = cx.create(Doc { name: "replace me" });
    assert_eq!(replaced.name, "by a constructor");
    assert_eq!(
        Scope::child::<BuiltFor>(&replaced).map(|b| b.0),
        Some("replace me")
    );
}

// ---------------------------------------------------------------------------------------------
// "Registrations nothing uses. A mod of a type that is never created through the registry (a
// nested parent that a mod builds without Cx::create is the likely case), a hook for an event
// nobody emits and a registration function that was never called are all accepted and do
// nothing. A registration function that runs twice applies its pure patches twice."
//
// "A child asked for under the wrong type. Scope::child returns None for a type that is not
// attached, which is also what a mod that is not registered looks like."

struct Panel {
    width: u32,
}
struct Strip {
    cells: u32,
}
struct Clock;

enum Never {}
impl Event for Never {
    type Parent = Panel;
    type Args<'a> = ();
}

fn widen(builder: &mut Builder) {
    builder.attach(|_, panel: &mut Panel| panel.width += 10);
}

#[test]
fn registrations_nothing_uses_are_accepted_and_do_nothing() {
    static RUNS: AtomicU32 = AtomicU32::new(0);
    let mut builder = Builder::new();
    // The nested parent is built without `Cx::create`: a bare `Strip`.
    builder.attach(|_, _: &mut Panel| Strip { cells: 0 });
    builder.attach(|_, strip: &mut Strip| {
        RUNS.fetch_add(1, Ordering::Relaxed);
        strip.cells += 1;
        Clock
    });
    builder.on::<Never>(|_, _, _| {
        RUNS.fetch_add(1, Ordering::Relaxed);
    });
    widen(&mut builder);
    widen(&mut builder);
    let registry = builder.build();
    let panel = registry.cx().create(Panel { width: 0 });

    assert_eq!(RUNS.load(Ordering::Relaxed), 0);
    assert_eq!(panel.width, 20, "the patch ran twice");
    // The strip is there under its bare type, without what its mod would have done.
    assert_eq!(Scope::child::<Strip>(&panel).map(|s| s.cells), Some(0));
    // Under the type it would have had if it had been created, nothing.
    assert!(Scope::child::<Scope<Strip>>(&panel).is_none());
    // Not attached, or not registered: the same `None`.
    assert!(Scope::child::<Clock>(&panel).is_none());
    assert!(Scope::child::<u8>(&panel).is_none());
}

#[test]
fn a_created_child_has_two_names() {
    let mut builder = Builder::new();
    builder.attach(|cx, _: &mut Panel| cx.create(Strip { cells: 0 }));
    builder.attach(|_, strip: &mut Strip| {
        strip.cells += 1;
        Clock
    });
    let registry = builder.build();
    let mut panel = registry.cx().create(Panel { width: 0 });
    assert!(Scope::child::<Strip>(&panel).is_none());
    assert!(Scope::child_mut::<Strip>(&mut panel).is_none());
    let strip = Scope::child::<Scope<Strip>>(&panel).expect("under the name of its scope");
    assert_eq!(strip.cells, 1);
    assert!(Scope::child::<Clock>(strip).is_some());
    assert!(Scope::child::<Clock>(&panel).is_none());
}
