//! Probes of what the move into the crate added to the research build: the duplicate report
//! that tells its cases apart by the constructor, a scope without methods (decision 2), and the
//! attacks of the audit brief that `probe` leaves at three positions out of four.
//!
//! One line per probe, `PROBE crate <id> <verdict>: <detail>`, with the verdicts of `probe`:
//! `OK` (what the crate docs state held), `DEFECT` (it did not), `NOTE` (a trap or a limit worth
//! knowing, with what was seen).

use std::cell::Cell;
use std::fmt::Write as _;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use di::{Builder, Cx, Event, EventMut, Registry, Scope};
use probes::*;

const C: &str = "crate";

fn verdict(ok: bool) -> &'static str {
    if ok { "OK" } else { "DEFECT" }
}

// ------------------------------------------------------------------ d1: the duplicate report
struct Doc;
struct Tag(#[allow(dead_code)] u32);

/// What a duplicate report says, reduced to the two things it has to get right: which of its
/// four forms it is, and what it tells the reader to do.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Told {
    /// "by this same call ... the call ran twice": one registration ran twice, one place.
    SameCallTwice,
    /// "... both with the same constructor ... run it once": one registration, two places.
    RunItOnce,
    /// "by another constructor that reports the same place ... a type of its own".
    OwnTypeOnePlace,
    /// "first at .., again at ..; ... every mod attaches a type of its own": two mods.
    OwnType,
    NotRejected,
    Other,
}

fn told(result: &Result<(), String>) -> Told {
    let Err(message) = result else { return Told::NotRejected };
    let places = message.matches(".rs:").count();
    let own_type = message.ends_with("so every mod attaches a type of its own");
    if message.contains("by this same call, at ") && message.contains("the call ran twice") && places == 1 {
        Told::SameCallTwice
    } else if message.ends_with("as when one registration runs twice: run it once") && places == 2 {
        Told::RunItOnce
    } else if message.contains("by another constructor that reports the same place") && own_type && places == 1 {
        Told::OwnTypeOnePlace
    } else if message.contains(": first at ") && message.contains(", again at ") && own_type && places == 2 {
        Told::OwnType
    } else {
        Told::Other
    }
}

/// The registration function of a mod crate that did not read the advice about `track_caller`.
fn register_plain(builder: &mut Builder) {
    builder.attach(|_, _: &mut Doc| Tag(1));
}

/// The registration function of a mod crate as the crate docs recommend it.
#[track_caller]
fn register_tracked(builder: &mut Builder) {
    builder.attach(|_, _: &mut Doc| Tag(2));
}

/// Another mod crate that attaches the same type to the same parent type.
#[track_caller]
fn register_rival(builder: &mut Builder) {
    builder.attach(|_, _: &mut Doc| Tag(3));
}

/// One registration function that attaches the same child type in two of its lines.
#[track_caller]
fn register_slip(builder: &mut Builder) {
    builder.attach(|_, _: &mut Doc| Tag(4));
    builder.attach(|_, _: &mut Doc| Tag(5));
}

/// One `attach` call that registers whatever constructor it is passed.
fn attach_given<F>(builder: &mut Builder, constructor: F)
where
    F: Fn(Cx<'_>, &mut Doc) -> Tag + Send + Sync + 'static,
{
    builder.attach(constructor);
}

/// A registration function that is generic: its closure has one type per `T`.
fn register_generic<T: 'static>(builder: &mut Builder) {
    builder.attach(|_, _: &mut Doc| Tag(size_of::<T>() as u32));
}

/// A constructor that a utility crate could export: one function item for every mod that uses
/// it with the same parent and child type.
fn fresh<P, V: Default>(_: Cx<'_>, _: &mut P) -> V {
    V::default()
}

fn tag_six(_: Cx<'_>, _: &mut Doc) -> Tag {
    Tag(6)
}

fn tag_seven(_: Cx<'_>, _: &mut Doc) -> Tag {
    Tag(7)
}

/// Runs the registration of every mod it is given: the calls are in a macro.
macro_rules! register_all {
    ($builder:expr, $($register:path),+) => {
        $( $register($builder); )+
    };
}

fn d1() {
    type Case = (&'static str, Told, fn() -> Result<(), String>);
    let cases: [Case; 17] = [
        // ---- one registration that ran twice
        ("a plain registration function run twice", Told::SameCallTwice, || {
            let mut b = Builder::new();
            register_plain(&mut b);
            caught(|| register_plain(&mut b))
        }),
        ("a tracked registration function run from two lines", Told::RunItOnce, || {
            let mut b = Builder::new();
            register_tracked(&mut b);
            caught(|| register_tracked(&mut b))
        }),
        ("a tracked registration function run twice by one line (a loop)", Told::SameCallTwice, || {
            let mut b = Builder::new();
            caught(|| {
                for _ in 0..2 {
                    register_tracked(&mut b);
                }
            })
        }),
        ("one attach call in a loop, capturing another value each time", Told::SameCallTwice, || {
            let mut b = Builder::new();
            caught(|| {
                for step in [1u32, 2] {
                    b.attach(move |_, _: &mut Doc| Tag(step));
                }
            })
        }),
        ("a tracked registration function run through a list of function pointers, twice", Told::SameCallTwice, || {
            let mut b = Builder::new();
            let list: [fn(&mut Builder); 2] = [register_tracked, register_tracked];
            caught(|| {
                for register in list {
                    register(&mut b);
                }
            })
        }),
        // ---- two mods that attach one type
        ("two closures in two places", Told::OwnType, || {
            let mut b = Builder::new();
            b.attach(|_, _: &mut Doc| Tag(8));
            caught(|| {
                b.attach(|_, _: &mut Doc| Tag(9));
            })
        }),
        ("two tracked registration functions of two mods", Told::OwnType, || {
            let mut b = Builder::new();
            register_tracked(&mut b);
            caught(|| register_rival(&mut b))
        }),
        ("a tracked and a plain registration function of two mods", Told::OwnType, || {
            let mut b = Builder::new();
            register_plain(&mut b);
            caught(|| register_tracked(&mut b))
        }),
        ("two function items", Told::OwnType, || {
            let mut b = Builder::new();
            b.attach(tag_six);
            caught(|| {
                b.attach(tag_seven);
            })
        }),
        ("two attach calls in one tracked registration function", Told::OwnTypeOnePlace, || {
            let mut b = Builder::new();
            caught(|| register_slip(&mut b))
        }),
        ("one attach call that is passed two closures", Told::OwnTypeOnePlace, || {
            let mut b = Builder::new();
            attach_given(&mut b, |_, _| Tag(10));
            caught(|| attach_given(&mut b, |_, _| Tag(11)))
        }),
        ("two tracked registration functions of two mods, run by one macro call", Told::OwnTypeOnePlace, || {
            let mut b = Builder::new();
            caught(|| {
                register_all!(&mut b, register_tracked, register_rival);
            })
        }),
        ("two tracked registration functions of two mods through a list of function pointers", Told::OwnType, || {
            let mut b = Builder::new();
            let list: [fn(&mut Builder); 2] = [register_tracked, register_rival];
            caught(|| {
                for register in list {
                    register(&mut b);
                }
            })
        }),
        // ---- where the type of the constructor does not tell the two cases apart
        ("two mods that pass their constructors as function pointers (documented)", Told::RunItOnce, || {
            let mut b = Builder::new();
            let first: fn(Cx<'_>, &mut Doc) -> Tag = tag_six;
            b.attach(first);
            let second: fn(Cx<'_>, &mut Doc) -> Tag = tag_seven;
            caught(|| {
                b.attach(second);
            })
        }),
        ("two mods that pass their constructors as boxed closures (documented)", Told::RunItOnce, || {
            type Boxed = Box<dyn Fn(Cx<'_>, &mut Doc) -> Tag + Send + Sync>;
            let mut b = Builder::new();
            let first: Boxed = Box::new(|_, _| Tag(12));
            b.attach(first);
            let second: Boxed = Box::new(|_, _| Tag(13));
            caught(|| {
                b.attach(second);
            })
        }),
        ("two mods that use one generic function item of a utility crate (not documented)", Told::RunItOnce, || {
            let mut b = Builder::new();
            b.attach(fresh::<Doc, Vec<String>>);
            caught(|| {
                b.attach(fresh::<Doc, Vec<String>>);
            })
        }),
        ("one generic registration function run for two type arguments", Told::OwnTypeOnePlace, || {
            let mut b = Builder::new();
            register_generic::<u8>(&mut b);
            caught(|| register_generic::<u64>(&mut b))
        }),
    ];
    let mut wrong = 0;
    for (name, expected, case) in cases {
        let result = case();
        let got = told(&result);
        wrong += usize::from(got != expected);
        report(
            C,
            &format!("d1 duplicate: {name}"),
            verdict(got == expected),
            format!("{got:?}: {}", result.err().unwrap_or_default()),
        );
    }

    // The registration on record is the first one, with its constructor, whatever was rejected
    // after it; and what was rejected left nothing behind.
    let mut b = Builder::new();
    register_tracked(&mut b);
    let rival = told(&caught(|| register_rival(&mut b)));
    let again = told(&caught(|| register_tracked(&mut b)));
    let rival_again = told(&caught(|| register_rival(&mut b)));
    let r = b.build();
    let children = Scope::child_count(&r.cx().create(Doc));
    let ok = (rival, again, rival_again, children) == (Told::OwnType, Told::RunItOnce, Told::OwnType, 1);
    wrong += usize::from(!ok);
    report(
        C,
        "d1 duplicate: the first registration stays on record",
        verdict(ok),
        format!(
            "after a first registration: a rival {rival:?}, the first again {again:?}, the rival again {rival_again:?}; a Doc has {children} child"
        ),
    );

    // Patches have no identity: a registration loop of patches is accepted and all of them run.
    let mut b = Builder::new();
    for step in 1..=1000u64 {
        b.attach(move |_, sum: &mut u64| *sum += step);
    }
    let r = b.build();
    let scope = r.cx().create(0u64);
    let ok = *scope == 500_500 && Scope::child_count(&scope) == 0 && size_of_val(&scope) == 24;
    wrong += usize::from(!ok);
    report(
        C,
        "d1 a registration loop of 1000 patches",
        verdict(ok),
        format!(
            "accepted; the parent is {} after one create (the sum of 1 to 1000 is 500500), {} children",
            *scope,
            Scope::child_count(&scope)
        ),
    );
    report(
        C,
        "d1 summary",
        verdict(wrong == 0),
        format!("{wrong} of 19 duplicate probes told something else than expected"),
    );
}

// ------------------------------------------------------------------ d2: a scope has no methods
/// A parent with a method for every name the API of a scope uses or used, with the signatures
/// the methods of a scope had in research/attach where a parent can have them. `Copy`, so that
/// the method that takes the parent by value can be called through the scope as well.
#[derive(Clone, Copy)]
struct Shadow {
    calls: u32,
}

enum Note {}
impl Event for Note {
    type Parent = Shadow;
    type Args<'a> = Vec<&'static str>;
}
enum NoteMut {}
impl EventMut for NoteMut {
    type Parent = Shadow;
    type Args<'a> = Vec<&'static str>;
}

impl Shadow {
    fn child<T: 'static>(&self) -> Option<&T> {
        None
    }
    fn child_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.calls += 1;
        None
    }
    fn child_count(&self) -> usize {
        4242
    }
    fn parts(&mut self) -> (&mut u32, &'static str) {
        (&mut self.calls, "the parts of the parent")
    }
    fn into_parent(self) -> &'static str {
        "the into_parent of the parent"
    }
    fn emit<E: Event<Parent = Shadow>>(&self, _: Cx<'_>, args: &mut E::Args<'_>) -> &'static str {
        let _ = args;
        "the emit of the parent"
    }
    fn emit_mut<E: EventMut<Parent = Shadow>>(&mut self, _: Cx<'_>, args: &mut E::Args<'_>) -> &'static str {
        let _ = args;
        self.calls += 1;
        "the emit_mut of the parent"
    }
    // The other names of the public API of `di`, for good measure.
    fn create(&self) -> &'static str {
        "the create of the parent"
    }
    fn depth(&self) -> u32 {
        77
    }
    fn get<T: 'static>(&self) -> Option<&T> {
        None
    }
    fn len(&self) -> usize {
        99
    }
    fn is_empty(&self) -> bool {
        false
    }
    fn cx(&self) -> &'static str {
        "the cx of the parent"
    }
    fn on(&self) -> &'static str {
        "the on of the parent"
    }
    fn attach(&self) -> &'static str {
        "the attach of the parent"
    }
}

struct Rider(u32);

fn d2() {
    let mut b = Builder::new();
    b.attach(|_, _: &mut Shadow| Rider(1)).on::<Note>(|_, _, _, seen| seen.push("the hook of Note")).on_mut::<NoteMut>(
        |_, _, rider, seen| {
            rider.0 += 1;
            seen.push("the hook of NoteMut")
        },
    );
    let r = b.build();
    let cx = r.cx();
    let mut scope = cx.create(Shadow { calls: 0 });
    let mut seen = Vec::new();

    // Every one of these is a method call on the scope, and every one reaches the parent.
    let through_scope = [
        format!("child::<Rider>() is_some: {}", scope.child::<Rider>().is_some()),
        format!("child_mut::<Rider>() is_some: {}", scope.child_mut::<Rider>().is_some()),
        format!("child_count(): {}", scope.child_count()),
        format!("parts().1: {}", scope.parts().1),
        format!("into_parent(): {}", scope.into_parent()),
        format!("emit::<Note>(cx, ..): {}", scope.emit::<Note>(cx, &mut seen)),
        format!("emit_mut::<NoteMut>(cx, ..): {}", scope.emit_mut::<NoteMut>(cx, &mut seen)),
        format!("create(): {}", scope.create()),
        format!("depth(): {}", scope.depth()),
        format!("get::<Rider>() is_some: {}", scope.get::<Rider>().is_some()),
        format!("len(): {}", scope.len()),
        format!("is_empty(): {}", scope.is_empty()),
        format!("cx(): {}", scope.cx()),
        format!("on(): {}", scope.on()),
        format!("attach(): {}", scope.attach()),
    ];
    let expected = [
        "child::<Rider>() is_some: false",
        "child_mut::<Rider>() is_some: false",
        "child_count(): 4242",
        "parts().1: the parts of the parent",
        "into_parent(): the into_parent of the parent",
        "emit::<Note>(cx, ..): the emit of the parent",
        "emit_mut::<NoteMut>(cx, ..): the emit_mut of the parent",
        "create(): the create of the parent",
        "depth(): 77",
        "get::<Rider>() is_some: false",
        "len(): 99",
        "is_empty(): false",
        "cx(): the cx of the parent",
        "on(): the on of the parent",
        "attach(): the attach of the parent",
    ];
    let no_hook_ran = seen.is_empty();
    let parent_calls = scope.calls;

    // What the scope does itself is reached by its associated functions and through the context,
    // with a parent whose methods have these very names.
    let own = (
        Scope::child::<Rider>(&scope).map(|rider| rider.0),
        Scope::child_mut::<Rider>(&mut scope).map(|rider| rider.0),
        Scope::child_count(&scope),
        Scope::parts(&mut scope).1.len(),
    );
    cx.emit::<Note>(&scope, &mut seen);
    cx.emit_mut::<NoteMut>(&mut scope, &mut seen);
    let rider_after = Scope::child::<Rider>(&scope).map(|rider| rider.0);
    let parent: Shadow = Scope::into_parent(scope);
    let ok = through_scope == expected
        && no_hook_ran
        && parent_calls == 2
        && own == (Some(1), Some(1), 1, 1)
        && seen == ["the hook of Note", "the hook of NoteMut"]
        && rider_after == Some(2)
        && parent.calls == 2;
    let mut detail = String::new();
    for line in &through_scope {
        let _ = write!(detail, "scope.{line}; ");
    }
    report(
        C,
        "d2 a-parent-with-the-names-of-the-scope-api",
        verdict(ok),
        format!(
            "{detail}no hook ran: {no_hook_ran}. Then Scope::child/child_mut/child_count/parts: {own:?}; cx.emit and cx.emit_mut ran {seen:?}; Scope::into_parent gave the parent with calls={}",
            parent.calls
        ),
    );

    // The same through `&Scope`, `&mut Scope`, a `Box` and an `Rc` of a scope: one more deref.
    let mut scope = cx.create(Shadow { calls: 0 });
    let shared: &Scope<Shadow> = &scope;
    let a = shared.child_count();
    let exclusive: &mut Scope<Shadow> = &mut scope;
    let b = (exclusive.parts().1, exclusive.child_count());
    let boxed = Box::new(cx.create(Shadow { calls: 0 }));
    let c = (boxed.child_count(), Scope::child_count(&boxed));
    let counted = Rc::new(cx.create(Shadow { calls: 0 }));
    let d = (counted.child_count(), Scope::child_count(&counted), Rc::strong_count(&counted));
    let ok = a == 4242 && b == ("the parts of the parent", 4242) && c == (4242, 1) && d == (4242, 1, 1);
    report(
        C,
        "d2 through-references-a-box-and-an-rc",
        verdict(ok),
        format!(
            "&Scope: {a}; &mut Scope: {b:?}; Box<Scope>: method {} function {}; Rc<Scope>: method {} function {}",
            c.0, c.1, d.0, d.1
        ),
    );

    // In generic code that knows the parent only by a trait.
    trait Counted {
        fn child_count(&self) -> usize;
    }
    impl Counted for Shadow {
        fn child_count(&self) -> usize {
            Shadow::child_count(self) + 1
        }
    }
    fn generic<P: Counted>(scope: &Scope<P>) -> (usize, usize) {
        (scope.child_count(), Scope::child_count(scope))
    }
    let generic = generic(&scope);
    report(
        C,
        "d2 in-generic-code",
        verdict(generic == (4243, 1)),
        format!(
            "`scope.child_count()` with `P: Counted` is the trait method of the parent ({}), `Scope::child_count(scope)` is {}",
            generic.0, generic.1
        ),
    );

    // What a scope still answers itself: the methods of the traits it implements, as for `Rc`.
    let debug = format!("{scope:?}", scope = cx.create(7u8));
    let into: Scope<u8> = cx.create(7u8).into();
    report(
        C,
        "d2 trait-methods-of-the-scope",
        "NOTE",
        format!(
            "`Scope` implements `Deref`, `DerefMut` and `Debug` (`{debug}`), and what std implements for every type (`Into`: `scope.into()` is the scope, {} child): with such a trait in scope, `scope.fmt(..)`, `scope.deref()`, `scope.into()`, `scope.type_id()`, `scope.borrow()` are answered by the scope before the parent is asked, as with `Rc` and `Box`; see the fixture `scope_trait_method_hides`",
            Scope::child_count(&into)
        ),
    );
}

// ------------------------------------------------------------------ d3: panics at every position
struct Parent(#[allow(dead_code)] Noisy);
struct Kid<const N: usize>(#[allow(dead_code)] Noisy);

const NAMES: [&str; 7] = ["one", "two", "three", "four", "five", "six", "seven"];

/// Seven mods with a child each, and a pure patch between them. With `bomb`, the child of that
/// position panics while it is dropped; with `fail`, the constructor of that position panics.
fn seven(log: &Log, bomb: Option<usize>, fail: Option<usize>) -> Registry {
    fn kid<const N: usize>(builder: &mut Builder, log: &Log, bomb: Option<usize>, fail: Option<usize>) {
        let log = log.clone();
        builder.attach(move |_, _: &mut Parent| {
            if fail == Some(N) {
                panic!("constructor {N} failed");
            }
            Kid::<N>(if bomb == Some(N) { Noisy::bomb(NAMES[N - 1], &log) } else { Noisy::new(NAMES[N - 1], &log) })
        });
        // A patch after every child: it leaves no node, so it must not shift anything.
        builder.attach(|_, _: &mut Parent| ());
    }
    let mut b = Builder::new();
    kid::<1>(&mut b, log, bomb, fail);
    kid::<2>(&mut b, log, bomb, fail);
    kid::<3>(&mut b, log, bomb, fail);
    kid::<4>(&mut b, log, bomb, fail);
    kid::<5>(&mut b, log, bomb, fail);
    kid::<6>(&mut b, log, bomb, fail);
    kid::<7>(&mut b, log, bomb, fail);
    b.build()
}

fn d3() {
    let newest_first = |count: usize| -> Vec<&'static str> {
        let mut names: Vec<&'static str> = NAMES[..count].iter().rev().copied().collect();
        names.push("parent");
        names
    };

    // A constructor panics, at every position: the children built before it go newest first,
    // then the parent, and nothing stays alive.
    let mut failures = Vec::new();
    for position in 1..=7 {
        let log = new_log();
        let r = seven(&log, None, Some(position));
        let before = live();
        let result = caught(|| r.cx().create(Parent(Noisy::new("parent", &log))));
        let order = take(&log);
        let ok = result.as_ref().err().is_some_and(|message| *message == format!("constructor {position} failed"))
            && order == newest_first(position - 1)
            && live() == before;
        if !ok {
            failures.push(format!("constructor {position}: {order:?}, live {}", live() - before));
        }
    }
    report(
        C,
        "d3 constructor-panic-at-every-position (7 mods with a patch after each)",
        verdict(failures.is_empty()),
        if failures.is_empty() {
            "positions 1 to 7: the children built so far dropped newest first, then the parent; nothing left alive"
                .to_string()
        } else {
            failures.join("; ")
        },
    );

    // A destructor panics, at every position, through `drop` and through `into_parent`: every
    // child is still dropped, newest first, then the parent.
    let mut failures = Vec::new();
    for position in 1..=7 {
        for through_into_parent in [false, true] {
            let log = new_log();
            let r = seven(&log, Some(position), None);
            let before = live();
            let scope = r.cx().create(Parent(Noisy::new("parent", &log)));
            let result =
                if through_into_parent { caught(|| drop(Scope::into_parent(scope))) } else { caught(|| drop(scope)) };
            let order = take(&log);
            let ok = result
                .as_ref()
                .err()
                .is_some_and(|message| *message == format!("{} panics while it is dropped", NAMES[position - 1]))
                && order == newest_first(7)
                && live() == before;
            if !ok {
                failures.push(format!(
                    "destructor {position} (into_parent: {through_into_parent}): {order:?}, live {}",
                    live() - before
                ));
            }
        }
    }
    report(
        C,
        "d3 destructor-panic-at-every-position (drop and into_parent)",
        verdict(failures.is_empty()),
        if failures.is_empty() {
            "positions 1 to 7, both ways: all seven children dropped newest first, then the parent; nothing left alive"
                .to_string()
        } else {
            failures.join("; ")
        },
    );

    // A hook panics, at every position of three, in both kinds of event: the hooks before it
    // ran, the ones after it did not, and the scope goes on.
    struct Host {
        ran: Vec<usize>,
    }
    enum Ping {}
    impl Event for Ping {
        type Parent = Host;
        type Args<'a> = Vec<usize>;
    }
    enum Poke {}
    impl EventMut for Poke {
        type Parent = Host;
        type Args<'a> = Vec<usize>;
    }
    struct Part<const N: usize>(u32);
    fn part<const N: usize>(builder: &mut Builder, armed: &Arc<AtomicUsize>) {
        let (shared, exclusive) = (armed.clone(), armed.clone());
        builder
            .attach(|_, _: &mut Host| Part::<N>(0))
            .on::<Ping>(move |_, _, _, seen| {
                if shared.load(Relaxed) == N {
                    panic!("hook {N} panics");
                }
                seen.push(N)
            })
            .on_mut::<Poke>(move |_, host, part, seen| {
                if exclusive.load(Relaxed) == N {
                    panic!("hook {N} panics");
                }
                part.0 += 1;
                host.ran.push(N);
                seen.push(N)
            });
    }
    let armed = Arc::new(AtomicUsize::new(0));
    let mut b = Builder::new();
    part::<1>(&mut b, &armed);
    part::<2>(&mut b, &armed);
    part::<3>(&mut b, &armed);
    let r = b.build();
    let cx = r.cx();
    let mut scope = cx.create(Host { ran: Vec::new() });
    let mut failures = Vec::new();
    for position in 1..=3usize {
        armed.store(position, Relaxed);
        let before: Vec<usize> = (1..position).collect();
        let mut seen = Vec::new();
        let shared = caught(|| cx.emit::<Ping>(&scope, &mut seen));
        let shared_ran = std::mem::take(&mut seen);
        scope.ran.clear();
        let exclusive = caught(|| cx.emit_mut::<Poke>(&mut scope, &mut seen));
        let ok = shared.is_err() && exclusive.is_err() && shared_ran == before && seen == before && scope.ran == before;
        if !ok {
            failures.push(format!("hook {position}: shared ran {shared_ran:?}, exclusive ran {seen:?}"));
        }
    }
    armed.store(0, Relaxed);
    let mut seen = Vec::new();
    cx.emit::<Ping>(&scope, &mut seen);
    cx.emit_mut::<Poke>(&mut scope, &mut seen);
    // Each `Part` counted the exclusive emits whose hooks reached it: 1 of 3 panicking runs
    // for the first... the first ran in rounds 2 and 3 and now, the second in round 3 and now.
    let counts = (
        Scope::child::<Part<1>>(&scope).map(|part| part.0),
        Scope::child::<Part<2>>(&scope).map(|part| part.0),
        Scope::child::<Part<3>>(&scope).map(|part| part.0),
    );
    let ok = failures.is_empty() && seen == [1, 2, 3, 1, 2, 3] && counts == (Some(3), Some(2), Some(1));
    report(
        C,
        "d3 hook-panic-at-every-position (shared and exclusive)",
        verdict(ok),
        format!(
            "positions 1 to 3: the hooks before the panicking one ran, the others did not {failures:?}; afterwards the same scope emits {seen:?} and its children counted {counts:?}"
        ),
    );
}

// ------------------------------------------------------------------ d4: events and types nobody mods
struct Lonely {
    heard: Cell<u32>,
}
enum Whisper {}
impl Event for Whisper {
    type Parent = Lonely;
    type Args<'a> = u32;
}
enum Shout {}
impl EventMut for Shout {
    type Parent = Lonely;
    type Args<'a> = u32;
}
enum Silence {}
impl Event for Silence {
    type Parent = Lonely;
    type Args<'a> = u32;
}

fn d4() {
    // A type nobody mods, with hooks that have no child: the hooks run, on a scope without
    // children, at depth 1.
    let mut b = Builder::new();
    b.on::<Whisper>(|cx, lonely, heard| {
        lonely.heard.set(lonely.heard.get() + 1);
        *heard += cx.depth();
    });
    b.on_mut::<Shout>(|cx, lonely, heard| {
        *lonely.heard.get_mut() += 10;
        *heard += cx.depth();
    });
    let r = b.build();
    let cx = r.cx();
    let mut scope = cx.create(Lonely { heard: Cell::new(0) });
    let mut heard = 0;
    cx.emit::<Whisper>(&scope, &mut heard);
    cx.emit_mut::<Shout>(&mut scope, &mut heard);
    cx.emit::<Silence>(&scope, &mut heard);
    let ok = heard == 2 && scope.heard.get() == 11 && Scope::child_count(&scope) == 0;
    report(
        C,
        "d4 emit-on-a-type-nobody-mods",
        verdict(ok),
        format!(
            "two events with a hook each and one without: heard {heard} (each hook at depth 1), the parent counted {}, {} children",
            scope.heard.get(),
            Scope::child_count(&scope),
        ),
    );
    // "A scope is the parent plus 16 bytes" (crate docs, Costs): for parents whose size is a
    // multiple of 8. A smaller parent is padded to the alignment of the link.
    let sizes = [
        ("()", size_of::<()>(), size_of::<Scope<()>>()),
        ("u8", size_of::<u8>(), size_of::<Scope<u8>>()),
        ("u32", size_of::<u32>(), size_of::<Scope<u32>>()),
        ("u64", size_of::<u64>(), size_of::<Scope<u64>>()),
        ("[u8; 9]", size_of::<[u8; 9]>(), size_of::<Scope<[u8; 9]>>()),
        ("u128", size_of::<u128>(), size_of::<Scope<u128>>()),
    ];
    let over: Vec<String> =
        sizes.iter().map(|(name, parent, scope)| format!("{name}: {parent} + {}", scope - parent)).collect();
    report(
        C,
        "d4 scope-bytes-over-the-parent",
        if sizes.iter().all(|(_, parent, scope)| scope - parent == 16) { "OK" } else { "NOTE" },
        format!(
            "the docs state `the parent plus 16 bytes`; measured, parent + what the scope adds: {}",
            over.join(", ")
        ),
    );

    // The same emits through a registry without any registration: nothing runs.
    let empty = Builder::new().build();
    let cx = empty.cx();
    let mut scope = cx.create(Lonely { heard: Cell::new(0) });
    let mut heard = 0;
    cx.emit::<Whisper>(&scope, &mut heard);
    cx.emit_mut::<Shout>(&mut scope, &mut heard);
    report(
        C,
        "d4 emit-through-an-empty-registry",
        verdict(heard == 0 && scope.heard.get() == 0),
        format!("heard {heard}"),
    );

    // An emit on a scope that sits in a `Box`, an `Rc` and a `RefCell` goes through one `&`.
    let mut b = Builder::new();
    b.attach(|_, _: &mut Lonely| 5u32).on::<Whisper>(|_, _, five, heard| *heard += *five);
    let r = b.build();
    let cx = r.cx();
    let boxed = Box::new(cx.create(Lonely { heard: Cell::new(0) }));
    let counted = Rc::new(cx.create(Lonely { heard: Cell::new(0) }));
    let celled = std::cell::RefCell::new(cx.create(Lonely { heard: Cell::new(0) }));
    let mut heard = 0;
    cx.emit::<Whisper>(&boxed, &mut heard);
    cx.emit::<Whisper>(&counted, &mut heard);
    cx.emit::<Whisper>(&celled.borrow(), &mut heard);
    cx.emit_mut::<Shout>(&mut celled.borrow_mut(), &mut heard);
    report(
        C,
        "d4 emit-on-a-scope-behind-a-pointer",
        verdict(heard == 15),
        format!("Box, Rc and RefCell: heard {heard}"),
    );

    // Only the registered closures are bounded: a parent, a child and the arguments of an event
    // that hold an `Rc`, registered and used.
    struct Bound {
        shared: Rc<Cell<u32>>,
    }
    struct Keeps(Rc<Cell<u32>>);
    enum Lend {}
    impl Event for Lend {
        type Parent = Bound;
        type Args<'a> = (Rc<Cell<u32>>, &'a Cell<u32>);
    }
    enum LendMut {}
    impl EventMut for LendMut {
        type Parent = Bound;
        type Args<'a> = Rc<Cell<u32>>;
    }
    let mut b = Builder::new();
    b.attach(|_, bound: &mut Bound| Keeps(Rc::clone(&bound.shared)))
        .on::<Lend>(|_, bound, keeps, (lent, borrowed)| {
            lent.set(lent.get() + 1);
            borrowed.set(Rc::strong_count(&keeps.0) as u32 + Rc::strong_count(&bound.shared) as u32);
        })
        .on_mut::<LendMut>(|_, bound, keeps, lent| {
            keeps.0 = Rc::clone(lent);
            bound.shared.set(bound.shared.get() + 100);
        });
    let r = b.build();
    let cx = r.cx();
    let mut scope = cx.create(Bound { shared: Rc::new(Cell::new(1)) });
    let lent = Rc::new(Cell::new(0));
    let borrowed = Cell::new(0);
    cx.emit::<Lend>(&scope, &mut (Rc::clone(&lent), &borrowed));
    cx.emit_mut::<LendMut>(&mut scope, &mut Rc::clone(&lent));
    let ok = lent.get() == 1 && borrowed.get() == 4 && scope.shared.get() == 101 && Rc::strong_count(&lent) == 2;
    drop(scope);
    report(
        C,
        "d4 rc-in-parent-child-and-arguments",
        verdict(ok && Rc::strong_count(&lent) == 1),
        format!(
            "a parent, a child and the arguments of both kinds of event hold an `Rc`: lent {}, counts seen by the hook {}, after the drop of the scope the lent Rc has {} owner",
            lent.get(),
            borrowed.get(),
            Rc::strong_count(&lent)
        ),
    );
}

fn main() {
    d1();
    d2();
    d3();
    d4();
}
