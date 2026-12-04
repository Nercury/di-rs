//! Behaviour of `di` through its public API, on small made-up types. The editor scenario in
//! `app` checks the same things across crates.
//! What `di` rejects while mods are registered is in `registration.rs`.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::panic_of;
use di::{Builder, Cx, Event, EventMut, Scope};

type Trace = Rc<RefCell<Vec<String>>>;

/// Records its drop.
struct Noisy(&'static str, Trace);

impl Drop for Noisy {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("drop {}", self.0));
    }
}

/// Records its drop and then panics.
struct Bomb(Noisy);

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("{} panicked while it was dropped", self.0.0);
    }
}

struct Parent(#[allow(dead_code)] Noisy);
struct Mid(#[allow(dead_code)] Noisy);

// Children have to differ in type, so the tests wrap `Noisy` in numbered types.
struct Kid<const N: usize>(#[allow(dead_code)] Noisy);

fn taken(trace: &Trace) -> Vec<String> {
    std::mem::take(&mut *trace.borrow_mut())
}

#[test]
fn a_patch_changes_the_parent_and_keeps_nothing() {
    let mut builder = Builder::new();
    builder.attach(|_, number: &mut u32| *number += 1);
    builder.attach(|_, number: &mut u32| *number *= 10);
    let registry = builder.build();
    let scope = registry.cx().create(1u32);
    assert_eq!(*scope, 20, "patches run in registration order");
    assert_eq!(scope.child_count(), 0);
    assert_eq!(size_of::<Scope<u32>>(), 24);
}

#[test]
fn patches_have_no_identity() {
    let mut builder = Builder::new();
    for step in [1, 2, 3] {
        builder.attach(move |_, number: &mut u32| *number += step);
    }
    assert_eq!(*builder.build().cx().create(0u32), 6);
}

#[test]
fn a_type_without_mods_gets_a_bare_scope() {
    let mut builder = Builder::new();
    builder.attach(|_, number: &mut u32| *number += 1);
    let registry = builder.build();
    let scope = registry.cx().create("text");
    assert_eq!(*scope, "text");
    assert_eq!(scope.child_count(), 0);
}

#[test]
fn children_drop_newest_first_and_the_parent_last() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    let noisy = |name| {
        let trace = trace.clone();
        move || Noisy(name, trace.clone())
    };
    let (first, second, third) = (noisy("first"), noisy("second"), noisy("third"));
    builder.attach(move |_, _: &mut Parent| Kid::<1>(first()));
    builder.attach(move |_, _: &mut Parent| Kid::<2>(second()));
    builder.attach(move |_, _: &mut Parent| Kid::<3>(third()));
    let registry = builder.build();
    drop(registry.cx().create(Parent(Noisy("parent", trace.clone()))));
    assert_eq!(taken(&trace), ["drop third", "drop second", "drop first", "drop parent"]);
}

#[test]
fn a_nested_scope_dies_inside_its_parent_scope() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    builder.attach({
        let trace = trace.clone();
        move |cx, _: &mut Parent| cx.create(Mid(Noisy("mid", trace.clone())))
    });
    builder.attach({
        let trace = trace.clone();
        move |_, _: &mut Mid| Noisy("leaf", trace.clone())
    });
    builder.attach({
        let trace = trace.clone();
        move |_, _: &mut Parent| Noisy("sibling", trace.clone())
    });
    let registry = builder.build();
    let scope = registry.cx().create(Parent(Noisy("parent", trace.clone())));
    assert_eq!(scope.child::<Scope<Mid>>().map(Scope::child_count), Some(1));
    drop(scope);
    assert_eq!(taken(&trace), ["drop sibling", "drop leaf", "drop mid", "drop parent"]);
}

#[test]
fn a_panicking_constructor_unwinds_what_was_built() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    builder.attach({
        let trace = trace.clone();
        move |_, _: &mut Parent| Kid::<1>(Noisy("first", trace.clone()))
    });
    builder.attach({
        let trace = trace.clone();
        move |_, _: &mut Parent| Kid::<2>(Noisy("second", trace.clone()))
    });
    builder.attach(|_, _: &mut Parent| -> Kid<3> { panic!("constructor failed") });
    builder.attach({
        let trace = trace.clone();
        move |_, _: &mut Parent| Kid::<4>(Noisy("never", trace.clone()))
    });
    let registry = builder.build();
    let (message, _) = panic_of(|| registry.cx().create(Parent(Noisy("parent", trace.clone())))).expect("a panic");
    assert_eq!(message, "constructor failed");
    assert_eq!(taken(&trace), ["drop second", "drop first", "drop parent"]);
    // The registry holds no state about creates in progress.
    assert_eq!(registry.cx().create(7u8).child_count(), 0);
}

#[test]
fn when_a_child_panics_in_its_drop_the_rest_still_drops_in_order() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    let noisy = |name| {
        let trace = trace.clone();
        move || Noisy(name, trace.clone())
    };
    let (first, second, third, fourth) = (noisy("first"), noisy("second"), noisy("third"), noisy("fourth"));
    builder.attach(move |_, _: &mut Parent| Kid::<1>(first()));
    builder.attach(move |_, _: &mut Parent| Kid::<2>(second()));
    builder.attach(move |_, _: &mut Parent| Bomb(third()));
    builder.attach(move |_, _: &mut Parent| Kid::<4>(fourth()));
    let registry = builder.build();
    let expected = ["drop fourth", "drop third", "drop second", "drop first", "drop parent"];

    let scope = registry.cx().create(Parent(Noisy("parent", trace.clone())));
    assert!(panic_of(|| drop(scope)).is_some());
    assert_eq!(taken(&trace), expected);

    let scope = registry.cx().create(Parent(Noisy("parent", trace.clone())));
    assert!(panic_of(|| scope.into_parent()).is_some());
    assert_eq!(taken(&trace), expected);
}

#[test]
fn children_are_reachable_by_type() {
    struct Marker;
    let mut builder = Builder::new();
    builder.attach(|_, text: &mut String| text.len());
    builder.attach(|_, _: &mut String| 'x');
    builder.attach(|_, _: &mut String| Marker);
    let registry = builder.build();
    let mut scope = registry.cx().create("four".to_string());
    assert_eq!(scope.child::<usize>(), Some(&4));
    assert_eq!(scope.child::<char>(), Some(&'x'));
    assert!(scope.child::<Marker>().is_some(), "a zero-sized child is kept like any other");
    assert_eq!(scope.child::<u8>(), None);
    *scope.child_mut::<usize>().unwrap() += 1;
    assert_eq!(scope.child::<usize>(), Some(&5));
    assert_eq!(scope.child_count(), 3);
    assert_eq!(format!("{scope:?}"), r#"Scope { parent: "four", children: 3 }"#);

    let (text, mut children) = scope.parts();
    text.push('!');
    *children.get_mut::<usize>().unwrap() = text.len();
    assert_eq!((children.len(), children.is_empty()), (3, false));
    assert_eq!(children.get::<char>(), Some(&'x'));
    assert_eq!((scope.as_str(), scope.child::<usize>()), ("four!", Some(&5)));
}

#[test]
fn into_parent_drops_the_children_first() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    builder.attach({
        let trace = trace.clone();
        move |_, _: &mut Parent| Noisy("child", trace.clone())
    });
    let registry = builder.build();
    let parent = registry.cx().create(Parent(Noisy("parent", trace.clone()))).into_parent();
    assert_eq!(taken(&trace), ["drop child"]);
    drop(parent);
    assert_eq!(taken(&trace), ["drop parent"]);
}

#[test]
fn a_parent_that_is_created_again_gets_its_mods_again() {
    let mut builder = Builder::new();
    builder.attach(|_, width: &mut u32| *width += 1);
    let registry = builder.build();
    let cx = registry.cx();
    let once = cx.create(800u32).into_parent();
    assert_eq!(once, 801);
    // The parent came back plain. Nothing in it says that the patch already ran.
    assert_eq!(*cx.create(once), 802);
}

struct Counter {
    value: u32,
}

/// Exclusive: hooks add to the counter and to their child.
struct Bump;
impl EventMut for Bump {
    type Parent = Counter;
    type Args<'a> = u32;
}

/// Shared: hooks append what they see to a borrowed line.
struct Describe;
impl Event for Describe {
    type Parent = Counter;
    type Args<'a> = &'a mut Vec<String>;
}

struct Doubler(u32);
struct Tripler(u32);
struct Silent;

fn counter_registry() -> di::Registry {
    let mut builder = Builder::new();
    builder.on::<Describe>(|_, counter, line| line.push(format!("before {}", counter.value)));
    builder
        .attach(|_, _: &mut Counter| Doubler(0))
        .on_mut::<Bump>(|_, counter, doubler, by| {
            counter.value += *by;
            doubler.0 += 2 * *by;
        })
        .on::<Describe>(|_, _, doubler, line| line.push(format!("doubler {}", doubler.0)));
    // A child without hooks sits between two that have them.
    builder.attach(|_, _: &mut Counter| Silent);
    builder.attach(|_, counter: &mut Counter| counter.value += 100).on::<Describe>(|_, counter, (), line| {
        line.push(format!("patch {}", counter.value));
    });
    builder
        .attach(|_, _: &mut Counter| Tripler(0))
        .on::<Describe>(|_, _, tripler, line| line.push(format!("tripler {}", tripler.0)))
        .on_mut::<Bump>(|_, _, tripler, by| tripler.0 += 3 * *by);
    builder.on_mut::<Bump>(|_, counter, by| counter.value += 1000 * *by);
    builder.build()
}

#[test]
fn hooks_get_the_parent_and_their_own_child_in_registration_order() {
    let registry = counter_registry();
    let cx = registry.cx();
    let mut counter = cx.create(Counter { value: 0 });
    assert_eq!(counter.value, 100);

    counter.emit_mut::<Bump>(cx, &mut 1);
    counter.emit_mut::<Bump>(cx, &mut 2);
    assert_eq!(counter.value, 100 + 3 + 3000);
    assert_eq!(counter.child::<Doubler>().map(|doubler| doubler.0), Some(6));
    assert_eq!(counter.child::<Tripler>().map(|tripler| tripler.0), Some(9));

    let mut line = Vec::new();
    counter.emit::<Describe>(cx, &mut &mut line);
    assert_eq!(line, ["before 3103", "doubler 6", "patch 3103", "tripler 9"]);
}

#[test]
fn an_event_without_hooks_does_nothing() {
    struct Unheard;
    impl Event for Unheard {
        type Parent = Counter;
        type Args<'a> = ();
    }
    impl EventMut for Unheard {
        type Parent = Counter;
        type Args<'a> = ();
    }
    let registry = counter_registry();
    let cx = registry.cx();
    let mut counter = cx.create(Counter { value: 0 });
    counter.emit::<Unheard>(cx, &mut ());
    counter.emit_mut::<Unheard>(cx, &mut ());
    assert_eq!(counter.value, 100);
}

#[test]
fn one_type_can_be_a_shared_and_an_exclusive_event() {
    struct Both;
    impl Event for Both {
        type Parent = u32;
        type Args<'a> = Vec<&'static str>;
    }
    impl EventMut for Both {
        type Parent = u32;
        type Args<'a> = Vec<&'static str>;
    }
    let mut builder = Builder::new();
    builder.on::<Both>(|_, _, seen| seen.push("shared"));
    builder.on_mut::<Both>(|_, _, seen| seen.push("exclusive"));
    let registry = builder.build();
    let cx = registry.cx();
    let mut scope = cx.create(0u32);
    let mut seen = Vec::new();
    scope.emit::<Both>(cx, &mut seen);
    assert_eq!(seen, ["shared"]);
    scope.emit_mut::<Both>(cx, &mut seen);
    assert_eq!(seen, ["shared", "exclusive"]);
}

struct Countdown(u32);
struct Forever;

/// Emitted by its own hook on a fresh scope, without an end.
struct Echo;
impl Event for Echo {
    type Parent = Forever;
    type Args<'a> = ();
}

#[test]
fn nesting_that_ends_is_fine_and_nesting_that_does_not_panics() {
    let mut builder = Builder::new();
    builder.max_depth(8);
    builder.attach(|cx, countdown: &mut Countdown| (countdown.0 > 0).then(|| cx.create(Countdown(countdown.0 - 1))));
    builder.attach(|cx, _: &mut Forever| Box::new(cx.create(Forever)));
    let registry = builder.build();
    let cx = registry.cx();

    // Eight creates with mods nested inside each other is the limit; the ninth panics.
    assert!(panic_of(|| cx.create(Countdown(7))).is_none());
    let (message, _) = panic_of(|| cx.create(Countdown(8))).expect("a panic");
    assert!(message.contains("Countdown") && message.contains("8 nested creates"), "{message}");
    let (message, _) = panic_of(|| cx.create(Forever)).expect("a panic");
    assert!(message.starts_with("di: creating `behaviour::Forever` inside 8 nested"), "{message}");
    assert!(message.contains("Builder::max_depth"), "{message}");
}

#[test]
fn a_hook_that_emits_its_own_event_again_panics_at_the_limit() {
    let mut builder = Builder::new();
    builder.on::<Echo>(|cx, _, _| cx.create(Forever).emit::<Echo>(cx, &mut ()));
    let registry = builder.build();
    let cx = registry.cx();
    let scope = cx.create(Forever);
    let (message, _) = panic_of(|| scope.emit::<Echo>(cx, &mut ())).expect("a panic");
    assert!(message.starts_with("di: emitting `behaviour::Echo` inside 64 nested"), "{message}");
}

#[test]
fn constructors_and_hooks_use_other_scopes_through_their_cx() {
    struct Outer {
        seen: u32,
    }
    struct Inner {
        pings: u32,
    }
    struct Ping;
    impl EventMut for Ping {
        type Parent = Inner;
        type Args<'a> = ();
    }
    struct Poke;
    impl EventMut for Poke {
        type Parent = Outer;
        type Args<'a> = ();
    }

    let mut builder = Builder::new();
    builder.on_mut::<Ping>(|_, inner, ()| inner.pings += 1);
    builder.attach(|cx, _: &mut Outer| cx.create(Inner { pings: 0 })).on_mut::<Poke>(|cx, outer, inner, ()| {
        // The hook's child is a scope of its own: the hook emits on it with the `Cx` it got.
        inner.emit_mut::<Ping>(cx, &mut ());
        outer.seen = inner.pings;
        assert_eq!(cx.depth(), 1);
    });
    let registry = builder.build();
    let cx = registry.cx();
    let mut outer = cx.create(Outer { seen: 0 });
    outer.emit_mut::<Poke>(cx, &mut ());
    outer.emit_mut::<Poke>(cx, &mut ());
    assert_eq!(outer.seen, 2);
}

#[test]
fn a_scope_of_another_registry_is_reported_when_its_children_differ() {
    let registry = counter_registry();
    let other = Builder::new().build();
    let bare = other.cx().create(Counter { value: 0 });
    let (message, _) = panic_of(|| bare.emit::<Describe>(registry.cx(), &mut &mut Vec::new())).expect("a panic");
    assert_eq!(
        message,
        "di: this scope of `behaviour::Counter` has no `behaviour::Doubler` where the registry of this Cx \
         attaches one; the scope was created through another registry"
    );

    // A scope whose children are of other types than the hooks expect.
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Counter| 'x');
    let other = builder.build();
    let mut wrong = other.cx().create(Counter { value: 0 });
    assert!(panic_of(|| wrong.emit_mut::<Bump>(registry.cx(), &mut 1)).is_some());
}

#[test]
fn many_children_are_created_and_dropped_in_a_loop() {
    // Children of one parent differ in type, so a deep chain through the public API needs as many
    // types; 64 here, and 10,000 in the scenario's scale check.
    struct Slot<const N: usize>(#[allow(dead_code)] Noisy);
    fn attach<const N: usize>(builder: &mut Builder, trace: &Trace) {
        let trace = trace.clone();
        builder.attach(move |_, _: &mut Parent| Slot::<N>(Noisy("slot", trace.clone())));
    }
    macro_rules! attach_all {
        ($builder:ident, $trace:ident: $($n:literal)*) => { $( attach::<$n>(&mut $builder, &$trace); )* };
    }
    let trace = Trace::default();
    let mut builder = Builder::new();
    attach_all!(builder, trace: 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31);
    attach_all!(builder, trace: 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59);
    attach_all!(builder, trace: 60 61 62 63);
    let registry = builder.build();
    let scope = registry.cx().create(Parent(Noisy("parent", trace.clone())));
    assert_eq!(scope.child_count(), 64);
    assert!(scope.child::<Slot<63>>().is_some());
    drop(scope);
    let dropped = taken(&trace);
    assert_eq!(dropped.len(), 65);
    assert_eq!(dropped.last().map(String::as_str), Some("drop parent"));
}

/// What a mod author writes: closures whose only annotation is the parent type of `attach`.
#[test]
fn closures_infer_without_annotations() {
    struct Canvas {
        strokes: Vec<String>,
    }
    struct Stroke;
    impl EventMut for Stroke {
        type Parent = Canvas;
        type Args<'a> = StrokeArgs<'a>;
    }
    struct StrokeArgs<'a> {
        name: &'a str,
        accepted: bool,
    }
    struct Paint;
    impl Event for Paint {
        type Parent = Canvas;
        type Args<'a> = (&'a mut String, usize);
    }
    struct Stats {
        strokes: usize,
    }

    let mut builder = Builder::new();
    builder
        .attach(|_, canvas: &mut Canvas| Stats { strokes: canvas.strokes.len() })
        .on_mut::<Stroke>(|_, canvas, stats, stroke| {
            canvas.strokes.push(stroke.name.to_string());
            stats.strokes += 1;
            stroke.accepted = true;
        })
        .on::<Paint>(|_, canvas, stats, (out, width)| {
            out.push_str(&format!("{:>width$}|{}", stats.strokes, canvas.strokes.join(","), width = *width));
        });
    builder.on::<Paint>(|_, _, (out, _)| out.push('.'));
    builder.on_mut::<Stroke>(|_, canvas, stroke| stroke.accepted &= canvas.strokes.len() < 3);
    let registry = builder.build();
    let cx: Cx<'_> = registry.cx();

    let mut canvas = cx.create(Canvas { strokes: Vec::new() });
    let mut stroke = StrokeArgs { name: "line", accepted: false };
    canvas.emit_mut::<Stroke>(cx, &mut stroke);
    assert!(stroke.accepted);
    let mut out = String::new();
    canvas.emit::<Paint>(cx, &mut (&mut out, 3));
    assert_eq!(out, "  1|line.");
}

#[test]
fn a_hook_that_panics_ends_the_emit_and_leaves_the_scope_usable() {
    struct Fuse {
        blown: bool,
    }
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Counter| Fuse { blown: false }).on_mut::<Bump>(|_, counter, fuse, by| {
        counter.value += *by;
        if !fuse.blown {
            fuse.blown = true;
            panic!("the fuse blew");
        }
    });
    builder.on_mut::<Bump>(|_, counter, by| counter.value += 10 * *by);
    let registry = builder.build();
    let cx = registry.cx();
    let mut counter = cx.create(Counter { value: 0 });

    let (message, _) = panic_of(|| counter.emit_mut::<Bump>(cx, &mut 1)).expect("a panic");
    assert_eq!(message, "the fuse blew");
    assert_eq!(counter.value, 1, "the hook after the one that panicked did not run");
    counter.emit_mut::<Bump>(cx, &mut 1);
    assert_eq!(counter.value, 1 + 1 + 10, "the scope and the registry go on as before");
    assert_eq!(counter.child::<Fuse>().map(|fuse| fuse.blown), Some(true));
}

fn count_up(_: Cx<'_>, counter: &mut Counter) -> Doubler {
    counter.value += 1;
    Doubler(counter.value)
}

fn double(_: Cx<'_>, counter: &mut Counter, doubler: &mut Doubler, by: &mut u32) {
    counter.value += *by;
    doubler.0 = 2 * counter.value;
}

fn describe(_: Cx<'_>, _: &Counter, doubler: &Doubler, line: &mut &mut Vec<String>) {
    line.push(format!("doubler {}", doubler.0));
}

#[test]
fn functions_register_like_closures() {
    let mut builder = Builder::new();
    builder.attach(count_up).on_mut::<Bump>(double).on::<Describe>(describe);
    let registry = builder.build();
    let cx = registry.cx();
    let mut counter = cx.create(Counter { value: 0 });
    counter.emit_mut::<Bump>(cx, &mut 4);
    let mut line = Vec::new();
    counter.emit::<Describe>(cx, &mut &mut line);
    assert_eq!((counter.value, line), (5, vec!["doubler 10".to_string()]));
}

#[test]
fn a_closure_kept_in_a_variable_registers_when_its_parameters_are_annotated() {
    // Outside the call that registers it, nothing tells the compiler what the parameters of a
    // closure are: it needs all four written out. One without captures is `Copy` and registers
    // as often as it is passed.
    let hook = |_: Cx<'_>, counter: &mut Counter, doubler: &mut Doubler, by: &mut u32| {
        counter.value += *by;
        doubler.0 += 1;
    };
    let mut builder = Builder::new();
    builder.attach(count_up).on_mut::<Bump>(hook).on_mut::<Bump>(hook);
    let registry = builder.build();
    let cx = registry.cx();
    let mut counter = cx.create(Counter { value: 0 });
    counter.emit_mut::<Bump>(cx, &mut 10);
    assert_eq!((counter.value, counter.child::<Doubler>().map(|doubler| doubler.0)), (21, Some(3)));
}

#[test]
fn a_registry_is_shared_like_any_value() {
    fn registry() -> di::Registry {
        let mut builder = Builder::new();
        builder.attach(|_, number: &mut u32| *number += 1);
        builder.build()
    }
    // By reference: a `Cx` is that reference and a depth.
    let local = registry();
    let (first, second) = (local.cx(), local.cx());
    assert_eq!((*first.create(1u32), *second.create(2u32)), (2, 3));

    // In an `Rc`, cloned as often as needed. A scope does not keep the registry alive and does
    // not need it to be dropped.
    let shared = Rc::new(registry());
    let also = Rc::clone(&shared);
    let scope = also.cx().create(5u32);
    drop((shared, also));
    assert_eq!(*scope, 6);

    // Leaked: the context is `Cx<'static>` and can be kept anywhere on this thread.
    let leaked: &'static di::Registry = Box::leak(Box::new(registry()));
    let cx: Cx<'static> = leaked.cx();
    assert_eq!(*cx.create(7u32), 8);
}

#[test]
fn with_a_limit_of_one_level_a_create_runs_its_mods_and_nests_nothing() {
    let mut builder = Builder::new();
    // A create is not nested in anything, a create inside it is.
    builder.max_depth(1);
    builder.attach(|cx, countdown: &mut Countdown| (countdown.0 > 0).then(|| cx.create(Countdown(countdown.0 - 1))));
    let registry = builder.build();
    let cx = registry.cx();
    assert_eq!(cx.create(Countdown(0)).child_count(), 1);
    let (message, _) = panic_of(|| cx.create(Countdown(1))).expect("a panic");
    assert!(message.starts_with("di: creating `behaviour::Countdown` inside 1 nested creates and emits"), "{message}");
}

/// A parent whose hook creates another one and emits on it, without an end.
struct Relay;
struct Pass;
impl Event for Pass {
    type Parent = Relay;
    type Args<'a> = u32;
}

#[test]
fn creates_and_emits_inside_each_other_take_one_level_each() {
    // A hook that emits again: every emit is one level. The relay it creates has no mods, and a
    // create that runs no mod takes no level.
    let mut builder = Builder::new();
    builder.on::<Pass>(|cx, _, rounds| {
        *rounds += 1;
        cx.create(Relay).emit::<Pass>(cx, rounds);
    });
    let registry = builder.build();
    let cx = registry.cx();
    let relay = cx.create(Relay);
    let mut rounds = 0;
    let (message, _) = panic_of(|| relay.emit::<Pass>(cx, &mut rounds)).expect("a panic");
    assert!(message.starts_with("di: emitting `behaviour::Pass` inside 64 nested"), "{message}");
    assert_eq!(rounds, 64);

    // A mod of `Ring` that emits on a gate while the ring is built, and a hook of that event
    // that creates the next ring: a create and an emit inside each other per ring, so the
    // default of 64 levels is reached after 32 rings.
    struct Ring;
    struct Gate;
    struct Toll;
    impl Event for Toll {
        type Parent = Gate;
        type Args<'a> = ();
    }
    let rings = Rc::new(std::cell::Cell::new(0));
    let mut builder = Builder::new();
    builder.attach({
        let rings = rings.clone();
        move |cx, _: &mut Ring| {
            rings.set(rings.get() + 1);
            cx.create(Gate).emit::<Toll>(cx, &mut ());
        }
    });
    builder.on::<Toll>(|cx, _, ()| drop(cx.create(Ring)));
    let registry = builder.build();
    let (message, _) = panic_of(|| registry.cx().create(Ring)).expect("a panic");
    assert!(message.starts_with("di: creating `behaviour::creates_and_emits_inside_each_other_take_one_level_each::Ring` inside 64 nested creates and emits"), "{message}");
    assert_eq!(rings.get(), 32, "two levels per ring");
}

#[test]
fn scopes_nested_by_a_loop_are_not_nested_creates() {
    /// Carries the scope that was created before it until its mod takes that over.
    struct Stage {
        below: Option<Box<Scope<Stage>>>,
    }
    struct Below(Option<Box<Scope<Stage>>>);

    let mut builder = Builder::new();
    builder.max_depth(1);
    builder.attach(|_, stage: &mut Stage| Below(stage.below.take()));
    let registry = builder.build();
    let cx = registry.cx();
    // Every create returns before the next one starts, so none is nested in another and the
    // limit of one level never fires. What grows is the depth of what the last scope owns.
    let mut top = cx.create(Stage { below: None });
    for _ in 0..200 {
        top = cx.create(Stage { below: Some(Box::new(top)) });
    }
    let mut levels = 1;
    let mut stage = &top;
    while let Some(Below(Some(below))) = stage.child::<Below>() {
        levels += 1;
        stage = below;
    }
    assert_eq!(levels, 201);
}

#[test]
fn the_parent_can_be_replaced_under_its_children() {
    struct Named(&'static str);
    /// Remembers the parent it was built for.
    struct BuiltFor(&'static str);
    struct Rename;
    impl EventMut for Rename {
        type Parent = Named;
        type Args<'a> = &'static str;
    }

    let mut builder = Builder::new();
    builder.attach(|_, named: &mut Named| BuiltFor(named.0)).on_mut::<Rename>(|_, named, _, to| *named = Named(to));
    let registry = builder.build();
    let cx = registry.cx();

    // By the holder, through `DerefMut`: a parent that never went through the registry now has
    // the child that was built for another one. Nothing in `di` notices.
    let mut scope = cx.create(Named("first"));
    let taken = std::mem::replace(&mut *scope, Named("swapped in"));
    assert_eq!((taken.0, scope.0), ("first", "swapped in"));
    assert_eq!(scope.child::<BuiltFor>().map(|built| built.0), Some("first"));

    // By a hook of an exclusive event: every mod can do what `DerefMut` lets the holder do.
    scope.emit_mut::<Rename>(cx, &mut "set by a hook");
    assert_eq!(scope.0, "set by a hook");
    assert_eq!(scope.child::<BuiltFor>().map(|built| built.0), Some("first"));

    // Two scopes swap their parents and keep their children.
    let mut other = cx.create(Named("second"));
    std::mem::swap(&mut *scope, &mut *other);
    assert_eq!((scope.0, scope.child::<BuiltFor>().map(|built| built.0)), ("second", Some("first")));
}

#[test]
fn the_scopes_own_methods_hide_methods_of_the_parent_with_their_names() {
    /// A tree node: a parent type that has methods named like the scope's.
    struct Node {
        children: Vec<u32>,
    }
    impl Node {
        fn child_count(&self) -> usize {
            self.children.len()
        }
        fn parts(&self) -> &[u32] {
            &self.children
        }
    }

    let registry = Builder::new().build();
    let mut scope = registry.cx().create(Node { children: vec![1, 2, 3] });
    // The method call finds the scope's own method first, and where the signatures agree
    // nothing tells: this counts the children the mods attached, not the node's.
    assert_eq!(scope.child_count(), 0);
    assert!(scope.parts().1.is_empty());
    // The parent's methods are behind an explicit dereference.
    assert_eq!((*scope).child_count(), 3);
    assert_eq!((*scope).parts(), [1, 2, 3]);
}

#[test]
fn a_hook_of_a_shared_event_changes_state_through_a_cell() {
    use std::cell::Cell;

    /// Counts in both kinds of event: the field that a shared event changes is a `Cell`.
    struct Tally {
        bumps: u32,
        described: Cell<u32>,
    }

    let mut builder = Builder::new();
    builder
        .attach(|_, _: &mut Counter| Tally { bumps: 0, described: Cell::new(0) })
        .on_mut::<Bump>(|_, _, tally, _| tally.bumps += 1)
        .on::<Describe>(|_, _, tally, line| {
            tally.described.set(tally.described.get() + 1);
            line.push(format!("bumped {} times, described {} times", tally.bumps, tally.described.get()));
        });
    let registry = builder.build();
    let cx = registry.cx();
    let mut counter = cx.create(Counter { value: 0 });
    counter.emit_mut::<Bump>(cx, &mut 1);
    let mut line = Vec::new();
    let shared = &counter;
    shared.emit::<Describe>(cx, &mut &mut line);
    shared.emit::<Describe>(cx, &mut &mut line);
    assert_eq!(line, ["bumped 1 times, described 1 times", "bumped 1 times, described 2 times"]);
}

#[test]
fn teardown_that_needs_the_parent_is_an_event_emitted_before_the_drop() {
    struct Session {
        name: &'static str,
    }
    /// Emitted by whoever holds a session, before it drops the scope.
    struct Closing;
    impl EventMut for Closing {
        type Parent = Session;
        type Args<'a> = &'a mut Vec<String>;
    }
    struct Journal(Trace);
    impl Drop for Journal {
        fn drop(&mut self) {
            // A child's `Drop` gets the child alone: no parent and no `Cx`, so no emit either.
            self.0.borrow_mut().push("journal dropped".to_string());
        }
    }

    let trace = Trace::default();
    let mut builder = Builder::new();
    builder
        .attach({
            let trace = trace.clone();
            move |_, _: &mut Session| Journal(trace.clone())
        })
        .on_mut::<Closing>(|_, session, journal, farewells| {
            journal.0.borrow_mut().push(format!("closing {}", session.name));
            farewells.push(format!("goodbye {}", session.name));
        });
    let registry = builder.build();
    let cx = registry.cx();

    let mut session = cx.create(Session { name: "one" });
    let mut farewells = Vec::new();
    session.emit_mut::<Closing>(cx, &mut &mut farewells);
    drop(session);
    assert_eq!(taken(&trace), ["closing one", "journal dropped"]);
    assert_eq!(farewells, ["goodbye one"]);

    // A scope that is dropped without the event skips the hooks: nothing emits on a drop.
    drop(cx.create(Session { name: "two" }));
    assert_eq!(taken(&trace), ["journal dropped"]);
}

/// The ways to have a `Cx` at hand where no reference to a local registry reaches.
#[test]
fn a_context_is_at_hand_where_the_registry_is_owned_carried_counted_or_leaked() {
    use std::fmt;

    fn registry() -> di::Registry {
        let mut builder = Builder::new();
        builder.on::<Describe>(|_, counter, line| line.push(format!("counter at {}", counter.value)));
        builder.on_mut::<Bump>(|_, counter, by| counter.value += *by);
        builder.build()
    }

    // One value owns the registry and the scopes created through it. It has no lifetime
    // parameter: its methods take the context from the field next to the scopes.
    struct App {
        registry: di::Registry,
        counters: Vec<Scope<Counter>>,
    }
    impl App {
        fn open(&mut self) {
            let counter = self.registry.cx().create(Counter { value: 0 });
            self.counters.push(counter);
        }
        fn bump_all(&mut self, mut by: u32) {
            let cx = self.registry.cx();
            for counter in &mut self.counters {
                counter.emit_mut::<Bump>(cx, &mut by);
            }
        }
    }
    let mut app = App { registry: registry(), counters: Vec::new() };
    app.open();
    app.open();
    app.bump_all(3);
    let moved = app;
    assert_eq!(moved.counters.iter().map(|counter| counter.value).sum::<u32>(), 6);

    // A signature that others fixed, here `Display`, has no room for a context: an adapter
    // carries the scope and the context together.
    struct Shown<'a>(&'a Scope<Counter>, Cx<'a>);
    impl fmt::Display for Shown<'_> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let mut line = Vec::new();
            self.0.emit::<Describe>(self.1, &mut &mut line);
            f.write_str(&line.join("; "))
        }
    }
    let local = registry();
    let counter = local.cx().create(Counter { value: 7 });
    assert_eq!(Shown(&counter, local.cx()).to_string(), "counter at 7");

    // A callback that has to be `'static` owns a counted registry, or copies the context of a
    // leaked one.
    let shared = Rc::new(registry());
    let callback: Box<dyn Fn(u32) -> u32> = Box::new({
        let shared = Rc::clone(&shared);
        move |mut by| {
            let cx = shared.cx();
            let mut counter = cx.create(Counter { value: 1 });
            counter.emit_mut::<Bump>(cx, &mut by);
            counter.value
        }
    });
    assert_eq!(callback(4), 5);
    let leaked: Cx<'static> = Box::leak(Box::new(registry())).cx();
    let callback: Box<dyn Fn() -> u32> = Box::new(move || leaked.create(Counter { value: 9 }).value);
    assert_eq!(callback(), 9);
}
