//! The section "Guarantees" of the crate docs, statement by statement. A test that fails here
//! is a statement of the docs that the crate does not keep.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use di::{Builder, Event, EventMut, Scope};
use support::{Bomb, Noisy, Trace, line_of, panic_of};

/// A child type per number.
struct Kid<const N: usize>(#[allow(dead_code)] Noisy);

// ---------------------------------------------------------------------------------------------
// Order. "The mods of a parent type run in registration order. The hooks of an event run in
// registration order. Children are dropped newest first, and the parent after them."

#[test]
fn order_mods_run_in_registration_order_patches_and_children_mixed() {
    struct Steps(Vec<u8>);
    struct A;
    struct B;
    let mut builder = Builder::new();
    builder.attach(|_, steps: &mut Steps| steps.0.push(1));
    builder.attach(|_, steps: &mut Steps| {
        steps.0.push(2);
        A
    });
    builder.attach(|_, steps: &mut Steps| steps.0.push(3));
    builder.attach(|_, steps: &mut Steps| {
        steps.0.push(4);
        B
    });
    builder.attach(|_, steps: &mut Steps| steps.0.push(5));
    let registry = builder.build();
    let scope = registry.cx().create(Steps(vec![0]));
    assert_eq!(scope.0, [0, 1, 2, 3, 4, 5]);
    assert_eq!(Scope::child_count(&scope), 2);
}

struct Stage;
struct Named(&'static str);
struct Other(&'static str);
struct Silent;
struct Last(&'static str);

enum Say {}
impl Event for Say {
    type Parent = Stage;
    type Args<'a> = Vec<String>;
}

enum SayMut {}
impl EventMut for SayMut {
    type Parent = Stage;
    type Args<'a> = Vec<String>;
}

#[test]
fn order_hooks_run_in_registration_order_free_attached_and_patch_hooks_interleaved() {
    let mut builder = Builder::new();
    builder.on::<Say>(|_, _, out| out.push("free1".into()));
    builder.on_mut::<SayMut>(|_, _, out| out.push("free1".into()));
    builder
        .attach(|_, _: &mut Stage| Named("a"))
        .on::<Say>(|_, _, child, out| out.push(format!("{}1", child.0)))
        .on_mut::<SayMut>(|_, _, child, out| out.push(format!("{}1", child.0)))
        .on::<Say>(|_, _, child, out| out.push(format!("{}2", child.0)))
        .on_mut::<SayMut>(|_, _, child, out| out.push(format!("{}2", child.0)));
    builder.on::<Say>(|_, _, out| out.push("free2".into()));
    builder.on_mut::<SayMut>(|_, _, out| out.push("free2".into()));
    builder
        .attach(|_, _: &mut Stage| ())
        .on::<Say>(|_, _, (), out| out.push("patch".into()))
        .on_mut::<SayMut>(|_, _, (), out| out.push("patch".into()));
    builder
        .attach(|_, _: &mut Stage| Other("b"))
        .on::<Say>(|_, _, child, out| out.push(format!("{}1", child.0)))
        .on_mut::<SayMut>(|_, _, child, out| out.push(format!("{}1", child.0)));
    builder.on::<Say>(|_, _, out| out.push("free3".into()));
    builder.on_mut::<SayMut>(|_, _, out| out.push("free3".into()));
    // A child without hooks between two that have some: the emit steps past it.
    builder.attach(|_, _: &mut Stage| Silent);
    builder
        .attach(|_, _: &mut Stage| Last("d"))
        .on::<Say>(|_, _, child, out| out.push(format!("{}1", child.0)))
        .on_mut::<SayMut>(|_, _, child, out| out.push(format!("{}1", child.0)));
    let registry = builder.build();
    let cx = registry.cx();
    let mut scope = cx.create(Stage);

    let expected = ["free1", "a1", "a2", "free2", "patch", "b1", "free3", "d1"];
    let mut said = Vec::new();
    cx.emit::<Say>(&scope, &mut said);
    assert_eq!(said, expected);
    let mut said = Vec::new();
    cx.emit_mut::<SayMut>(&mut scope, &mut said);
    assert_eq!(said, expected);
}

struct Bar(#[allow(dead_code)] Noisy);
struct Win(#[allow(dead_code)] Noisy);

#[test]
fn order_children_drop_newest_first_then_the_parent_also_when_nested() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    let t = trace.clone();
    builder.attach(move |_, _: &mut Win| Kid::<1>(Noisy("logger", t.clone())));
    let t = trace.clone();
    builder.attach(move |cx, _: &mut Win| cx.create(Bar(Noisy("bar", t.clone()))));
    let t = trace.clone();
    builder.attach(move |_, _: &mut Win| Kid::<2>(Noisy("newest", t.clone())));
    let t = trace.clone();
    builder.attach(move |_, _: &mut Bar| Kid::<1>(Noisy("clock", t.clone())));
    let t = trace.clone();
    builder.attach(move |_, _: &mut Bar| Kid::<2>(Noisy("x", t.clone())));
    let registry = builder.build();
    let scope = registry.cx().create(Win(Noisy("window", trace.clone())));
    assert!(trace.take().is_empty());
    drop(scope);
    assert_eq!(
        trace.take(),
        [
            "drop newest",
            "drop x",
            "drop clock",
            "drop bar",
            "drop logger",
            "drop window"
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// One child per type. "A second Builder::attach of the same parent and child type panics where
// it is called. The message names both call sites and tells two causes apart by the
// constructor ... Pure patches have no identity: every attach that returns () adds one."

struct Desk;

enum Ask {}
impl Event for Ask {
    type Parent = Desk;
    type Args<'a> = Vec<&'static str>;
}

#[test]
fn one_child_per_type_second_attach_panics_at_its_call_and_names_both_sites() {
    let mut builder = Builder::new();
    #[rustfmt::skip]
    let first_line = { builder.attach(|_, _: &mut Desk| String::from("first")); line!() };
    #[rustfmt::skip]
    let (message, raised_at, second_line) = { let (m, at) = panic_of(|| { builder.attach(|_, _: &mut Desk| String::from("second")).on::<Ask>(|_, _, _, out| out.push("hook of the second")); }).expect("a panic"); (m, at, line!()) };

    assert!(raised_at.contains("guarantees.rs"), "{raised_at}");
    assert_eq!(
        line_of(&raised_at),
        second_line,
        "reported where it is called"
    );
    assert!(
        message.contains(&format!("guarantees.rs:{first_line}:")),
        "{message}"
    );
    assert!(
        message.contains(&format!("guarantees.rs:{second_line}:")),
        "{message}"
    );
    assert!(message.contains("`alloc::string::String`"), "{message}");
    assert!(message.contains("`guarantees::Desk`"), "{message}");
    // Another constructor: a second mod.
    assert!(
        message.ends_with("so every mod attaches a type of its own"),
        "{message}"
    );

    // The builder goes on, the first registration stays, and nothing of the second is in.
    let registry = builder.build();
    let cx = registry.cx();
    let desk = cx.create(Desk);
    assert_eq!(Scope::child_count(&desk), 1);
    assert_eq!(
        Scope::child::<String>(&desk).map(String::as_str),
        Some("first")
    );
    let mut answers = Vec::new();
    cx.emit::<Ask>(&desk, &mut answers);
    assert!(answers.is_empty(), "{answers:?}");
}

#[track_caller]
fn register_tag(builder: &mut Builder, tag: u8) {
    builder.attach(move |_, _: &mut Desk| tag);
}

#[track_caller]
fn register_other_tag(builder: &mut Builder) {
    builder.attach(|_, _: &mut Desk| 9u8);
}

#[test]
fn one_child_per_type_the_cause_is_told_by_the_constructor_not_by_the_call_site() {
    // The same constructor from two places, with different captures: one registration, twice.
    let mut builder = Builder::new();
    register_tag(&mut builder, 1);
    let (twice, at) = panic_of(|| register_tag(&mut builder, 2)).expect("a panic");
    assert!(twice.ends_with("run it once"), "{twice}");
    assert!(at.contains("guarantees.rs"), "track_caller: {at}");
    assert_eq!(twice.matches("guarantees.rs:").count(), 2, "{twice}");

    // Another constructor: two mods, wherever they are called from.
    let (two_mods, _) = panic_of(|| register_other_tag(&mut builder)).expect("a panic");
    assert!(
        two_mods.ends_with("so every mod attaches a type of its own"),
        "{two_mods}"
    );
    assert!(!two_mods.contains("run it once"), "{two_mods}");

    // The same constructor from the same place: a loop.
    let mut builder = Builder::new();
    let (looped, _) = panic_of(|| {
        for tag in 0..2 {
            register_tag(&mut builder, tag);
        }
    })
    .expect("a panic");
    assert!(looped.contains("the call ran twice"), "{looped}");
}

// `Builder::attach`: "Constructors that are passed as function pointers or as boxed closures of
// one signature share a type, and are taken for the same constructor."
#[test]
fn one_child_per_type_boxed_constructors_share_a_type() {
    type Boxed = Box<dyn Fn(di::Cx<'_>, &mut Desk) -> u64 + Send + Sync>;
    let mut builder = Builder::new();
    let first: Boxed = Box::new(|_, _| 1);
    let second: Boxed = Box::new(|_, _| 2);
    builder.attach(first);
    let (message, _) = panic_of(|| {
        builder.attach(second);
    })
    .expect("a panic");
    // Two different closures, and the report says one registration ran twice.
    assert!(message.ends_with("run it once"), "{message}");
    let registry = builder.build();
    assert_eq!(Scope::child::<u64>(&registry.cx().create(Desk)), Some(&1));
}

#[test]
fn one_child_per_type_pure_patches_have_no_identity() {
    let mut builder = Builder::new();
    for _ in 0..3 {
        builder.attach(|_, count: &mut u32| *count += 1);
    }
    let registry = builder.build();
    let scope = registry.cx().create(0u32);
    assert_eq!(*scope, 3);
    assert_eq!(Scope::child_count(&scope), 0);
}

// ---------------------------------------------------------------------------------------------
// "A panic in a constructor drops the children built so far, newest first, then the parent, and
// continues. The registry keeps no state about creates in progress, so it stays usable."

struct Par(#[allow(dead_code)] Noisy);

#[test]
fn constructor_panic_drops_children_newest_first_then_parent_and_registry_stays_usable() {
    let trace = Trace::default();
    let armed = Arc::new(AtomicBool::new(true));
    let mut builder = Builder::new();
    let t = trace.clone();
    builder.attach(move |_, _: &mut Par| Kid::<1>(Noisy("k1", t.clone())));
    let t = trace.clone();
    builder.attach(move |_, _: &mut Par| Kid::<2>(Noisy("k2", t.clone())));
    let (t, fuse) = (trace.clone(), armed.clone());
    builder.attach(move |_, _: &mut Par| {
        if fuse.load(Ordering::Relaxed) {
            panic!("boom in the third constructor");
        }
        Kid::<3>(Noisy("k3", t.clone()))
    });
    let t = trace.clone();
    builder.attach(move |_, _: &mut Par| {
        t.push("fourth ran");
        Kid::<4>(Noisy("k4", t.clone()))
    });
    let registry = builder.build();
    let cx = registry.cx();

    let (message, _) = panic_of(|| cx.create(Par(Noisy("parent", trace.clone())))).expect("panic");
    assert_eq!(message, "boom in the third constructor", "it continues");
    assert_eq!(trace.take(), ["drop k2", "drop k1", "drop parent"]);

    armed.store(false, Ordering::Relaxed);
    let scope = cx.create(Par(Noisy("parent", trace.clone())));
    assert_eq!(Scope::child_count(&scope), 4);
    drop(scope);
    assert_eq!(
        trace.take(),
        [
            "fourth ran",
            "drop k4",
            "drop k3",
            "drop k2",
            "drop k1",
            "drop parent"
        ]
    );
}

#[test]
fn constructor_panic_in_a_nested_create_unwinds_inner_then_outer() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    let t = trace.clone();
    builder.attach(move |_, _: &mut Win| Kid::<1>(Noisy("logger", t.clone())));
    let t = trace.clone();
    builder.attach(move |cx, _: &mut Win| cx.create(Bar(Noisy("bar", t.clone()))));
    let t = trace.clone();
    builder.attach(move |_, _: &mut Bar| Kid::<1>(Noisy("clock", t.clone())));
    builder.attach(|_, _: &mut Bar| -> Kid<2> { panic!("boom in the bar") });
    let registry = builder.build();
    let caught = panic_of(|| registry.cx().create(Win(Noisy("window", trace.clone()))));
    assert_eq!(caught.expect("a panic").0, "boom in the bar");
    assert_eq!(
        trace.take(),
        ["drop clock", "drop bar", "drop logger", "drop window"]
    );
}

// ---------------------------------------------------------------------------------------------
// "A panic in a child's destructor does not disturb the order: the older children are still
// dropped newest first, then the parent, while the panic unwinds."

enum Kind {
    Quiet,
    Bomb,
}

fn scope_with(kinds: [Kind; 3], trace: &Trace) -> (di::Registry, Par) {
    struct Maybe(
        #[allow(dead_code)] Option<Noisy>,
        #[allow(dead_code)] Option<Bomb>,
    );
    fn make(name: &'static str, kind: &Kind, trace: &Trace) -> Maybe {
        match kind {
            Kind::Quiet => Maybe(Some(Noisy(name, trace.clone())), None),
            Kind::Bomb => Maybe(None, Some(Bomb(name, trace.clone()))),
        }
    }
    struct Slot<const N: usize>(#[allow(dead_code)] Maybe);

    let mut builder = Builder::new();
    let [first, second, third] = kinds;
    let t = trace.clone();
    builder.attach(move |_, _: &mut Par| Slot::<1>(make("k1", &first, &t)));
    let t = trace.clone();
    builder.attach(move |_, _: &mut Par| Slot::<2>(make("k2", &second, &t)));
    let t = trace.clone();
    builder.attach(move |_, _: &mut Par| Slot::<3>(make("k3", &third, &t)));
    (builder.build(), Par(Noisy("parent", trace.clone())))
}

#[test]
fn destructor_panic_keeps_the_order_wherever_the_bomb_sits() {
    let all = ["drop k3", "drop k2", "drop k1", "drop parent"];
    for bomb_at in 0..3 {
        let trace = Trace::default();
        let mut kinds = [Kind::Quiet, Kind::Quiet, Kind::Quiet];
        kinds[bomb_at] = Kind::Bomb;
        let (registry, parent) = scope_with(kinds, &trace);
        let scope = registry.cx().create(parent);
        let (message, _) = panic_of(move || drop(scope)).expect("the bomb goes off");
        assert_eq!(
            message,
            format!("k{} panicked while it was dropped", bomb_at + 1)
        );
        assert_eq!(trace.take(), all, "bomb in slot {}", bomb_at + 1);
    }
}

#[test]
fn destructor_panic_in_into_parent_drops_the_parent_too() {
    let trace = Trace::default();
    let (registry, parent) = scope_with([Kind::Quiet, Kind::Bomb, Kind::Quiet], &trace);
    let scope = registry.cx().create(parent);
    let caught = panic_of(move || Scope::into_parent(scope));
    assert!(caught.is_some());
    assert_eq!(
        trace.take(),
        ["drop k3", "drop k2", "drop k1", "drop parent"]
    );
}

// "If a second destructor panics during that unwind the process aborts": tests/abort.rs.

// ---------------------------------------------------------------------------------------------
// "A panic in a hook ends the emit: the hooks after it do not run. Nothing of di is left in a
// state that needs repair, and the scope stays usable."

struct Board(Vec<&'static str>);

enum Poke {}
impl Event for Poke {
    type Parent = Board;
    type Args<'a> = Vec<&'static str>;
}

enum PokeMut {}
impl EventMut for PokeMut {
    type Parent = Board;
    type Args<'a> = Vec<&'static str>;
}

#[test]
fn hook_panic_ends_the_emit_and_the_scope_stays_usable() {
    let armed = Arc::new(AtomicBool::new(true));
    let mut builder = Builder::new();
    let (fuse, fuse_mut) = (armed.clone(), armed.clone());
    builder
        .attach(|_, _: &mut Board| 1u8)
        .on::<Poke>(|_, _, _, out| out.push("h1"))
        .on_mut::<PokeMut>(|_, board, n, out| {
            *n += 1;
            board.0.push("h1");
            out.push("h1")
        });
    builder
        .attach(|_, _: &mut Board| 2u16)
        .on::<Poke>(move |_, _, _, out| {
            if fuse.load(Ordering::Relaxed) {
                panic!("boom in h2");
            }
            out.push("h2")
        })
        .on_mut::<PokeMut>(move |_, _, _, out| {
            if fuse_mut.load(Ordering::Relaxed) {
                panic!("boom in h2 mut");
            }
            out.push("h2")
        });
    builder
        .attach(|_, _: &mut Board| 3u32)
        .on::<Poke>(|_, _, _, out| out.push("h3"))
        .on_mut::<PokeMut>(|_, _, _, out| out.push("h3"));
    let registry = builder.build();
    let cx = registry.cx();
    let mut scope = cx.create(Board(Vec::new()));

    let mut out = Vec::new();
    let caught = panic_of(|| cx.emit::<Poke>(&scope, &mut out));
    assert_eq!(caught.expect("a panic").0, "boom in h2");
    assert_eq!(out, ["h1"], "the hook after the panic did not run");

    let mut out = Vec::new();
    let caught = panic_of(|| cx.emit_mut::<PokeMut>(&mut scope, &mut out));
    assert_eq!(caught.expect("a panic").0, "boom in h2 mut");
    assert_eq!(out, ["h1"]);

    // Usable: what the first hook changed is there, the children are, and emits work.
    armed.store(false, Ordering::Relaxed);
    assert_eq!(scope.0, ["h1"]);
    assert_eq!(Scope::child::<u8>(&scope), Some(&2));
    assert_eq!(Scope::child_count(&scope), 3);
    let mut out = Vec::new();
    cx.emit::<Poke>(&scope, &mut out);
    cx.emit_mut::<PokeMut>(&mut scope, &mut out);
    assert_eq!(out, ["h1", "h2", "h3", "h1", "h2", "h3"]);
    assert_eq!(Scope::child::<u8>(&scope), Some(&3));
}

// ---------------------------------------------------------------------------------------------
// "Nesting is bounded. ... Each create of a type that has mods, and each emit of an event that
// has hooks, nests one level; at Builder::max_depth levels (64 unless set) the next one panics
// with a message that names the type ... A create and an emit that run inside each other take
// a level each, so mods that alternate them get half as many rounds as levels."

struct Folder {
    left: u32,
}

fn folders(max_depth: Option<u32>) -> di::Registry {
    let mut builder = Builder::new();
    if let Some(levels) = max_depth {
        builder.max_depth(levels);
    }
    builder.attach(|cx, folder: &mut Folder| {
        (folder.left > 0).then(|| {
            cx.create(Folder {
                left: folder.left - 1,
            })
        })
    });
    builder.build()
}

#[test]
fn nesting_default_limit_is_64_levels_and_the_message_names_the_type() {
    let registry = folders(None);
    let cx = registry.cx();
    // 64 creates inside each other.
    drop(cx.create(Folder { left: 63 }));
    // The 65th.
    let (message, _) = panic_of(|| cx.create(Folder { left: 64 })).expect("the limit");
    assert!(
        message.starts_with("di: creating `guarantees::Folder` inside 64 nested creates and emits"),
        "{message}"
    );

    let registry = folders(Some(3));
    let cx = registry.cx();
    drop(cx.create(Folder { left: 2 }));
    assert!(panic_of(|| cx.create(Folder { left: 3 })).is_some());

    let registry = folders(Some(u32::MAX));
    drop(registry.cx().create(Folder { left: 200 }));
}

struct Top;
struct Plain;
struct Modded;

enum Unhooked {}
impl Event for Unhooked {
    type Parent = Plain;
    type Args<'a> = ();
}

enum Hooked {}
impl Event for Hooked {
    type Parent = Plain;
    type Args<'a> = ();
}

#[test]
fn nesting_only_types_with_mods_and_events_with_hooks_count() {
    let seen = Arc::new(AtomicU32::new(u32::MAX));
    let mut builder = Builder::new();
    builder.max_depth(1);
    let depth = seen.clone();
    builder.attach(move |cx, _: &mut Top| {
        depth.store(cx.depth(), Ordering::Relaxed);
        // At the limit: a type without mods and an event without hooks still go through.
        let plain = cx.create(Plain);
        cx.emit::<Unhooked>(&plain, &mut ());
    });
    builder.attach(|_, _: &mut Modded| ());
    builder.on::<Hooked>(|_, _, _| ());
    let registry = builder.build();
    let cx = registry.cx();
    assert_eq!(cx.depth(), 0);
    drop(cx.create(Top));
    assert_eq!(seen.load(Ordering::Relaxed), 1);

    // The same place with a type that has mods, and with an event that has hooks: the limit.
    let mut builder = Builder::new();
    builder.max_depth(1);
    builder.attach(|cx, _: &mut Top| drop(cx.create(Modded)));
    builder.attach(|_, _: &mut Modded| ());
    let registry = builder.build();
    let (message, _) = panic_of(|| registry.cx().create(Top)).expect("the limit");
    assert!(
        message.starts_with("di: creating `guarantees::Modded` inside 1 nested"),
        "{message}"
    );

    let mut builder = Builder::new();
    builder.max_depth(1);
    builder.attach(|cx, _: &mut Top| cx.emit::<Hooked>(&cx.create(Plain), &mut ()));
    builder.on::<Hooked>(|_, _, _| ());
    let registry = builder.build();
    let (message, _) = panic_of(|| registry.cx().create(Top)).expect("the limit");
    assert!(
        message.starts_with("di: emitting `guarantees::Hooked` inside 1 nested"),
        "{message}"
    );
}

struct Ping {
    left: u32,
}
struct Bell;

enum Echo {}
impl Event for Echo {
    type Parent = Bell;
    type Args<'a> = u32;
}

#[test]
fn nesting_alternating_create_and_emit_gets_half_as_many_rounds() {
    let mut builder = Builder::new();
    builder.attach(|cx, ping: &mut Ping| {
        if ping.left > 0 {
            // `Bell` has no mods: creating it does not count.
            let bell = cx.create(Bell);
            cx.emit::<Echo>(&bell, &mut (ping.left - 1));
        }
    });
    builder.on::<Echo>(|cx, _, left| drop(cx.create(Ping { left: *left })));
    let registry = builder.build();
    let cx = registry.cx();
    // 32 rounds: 32 creates of `Ping`, the emits between them.
    drop(cx.create(Ping { left: 31 }));
    // The 33rd create of `Ping` would be the 65th level.
    let (message, _) = panic_of(|| cx.create(Ping { left: 32 })).expect("the limit");
    assert!(
        message.starts_with("di: creating `guarantees::Ping` inside 64 nested"),
        "{message}"
    );
}

// ---------------------------------------------------------------------------------------------
// "Checked when registering, with a panic that is reported at the caller: a second child of a
// type for one parent type; a mod of a Scope<X> where X was meant; a depth limit of zero."

#[track_caller]
fn register_for_a_scope(builder: &mut Builder) {
    builder.attach(|_, _: &mut Scope<Desk>| 1u8);
}

#[test]
fn registering_panics_are_reported_at_the_caller() {
    let mut builder = Builder::new();
    #[rustfmt::skip]
    let (scope_mod, line) = (panic_of(|| { builder.attach(|_, _: &mut Scope<Desk>| 1u8); }).expect("a panic"), line!());
    assert!(scope_mod.0.contains("would never run"), "{}", scope_mod.0);
    assert!(scope_mod.1.contains("guarantees.rs"), "{}", scope_mod.1);
    assert_eq!(line_of(&scope_mod.1), line);

    // Through a registration function that is `#[track_caller]`: the caller of that function.
    #[rustfmt::skip]
    let (tracked, line) = (panic_of(|| register_for_a_scope(&mut builder)).expect("a panic"), line!());
    assert_eq!(line_of(&tracked.1), line);

    #[rustfmt::skip]
    let (zero, line) = (panic_of(|| builder.max_depth(0)).expect("a panic"), line!());
    assert!(zero.0.contains("max_depth(0)"), "{}", zero.0);
    assert!(zero.1.contains("guarantees.rs"), "{}", zero.1);
    assert_eq!(line_of(&zero.1), line);
}

// ---------------------------------------------------------------------------------------------
// "No recursion per child": tests/many_children.rs.
