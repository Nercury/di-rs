//! What `di` rejects while mods are registered, each with a panic that is reported at the
//! caller: a second child of a type for one parent type, a mod of a scope, and a depth limit of
//! zero.
//!
//! The registrations here run outside of any plugin, as the app's own mods do, so `di` names
//! them by their place alone; `plugins.rs` has what a plugin adds to the same messages.

mod common;

use common::{Noisy, Trace, panic_of};
use di::{Builder, Cx, Scope};

struct Mid(#[allow(dead_code)] Noisy);

struct Countdown(u32);

fn attach_a_counter(builder: &mut Builder) {
    builder.attach(|_, number: &mut u32| u64::from(*number));
}

fn attach_another_counter(builder: &mut Builder) {
    builder.attach(|_, number: &mut u32| u64::from(*number) + 1);
}

/// A registration function with `#[track_caller]`: the places `di` reports are those
/// of its callers.
#[track_caller]
fn attach_a_tracked_counter(builder: &mut Builder) {
    builder.attach(|_, number: &mut u32| i8::try_from(*number).unwrap_or(i8::MAX));
}

/// The places of this file that `message` names, in order, each as `:line:column`.
fn places_in(message: &str) -> Vec<&str> {
    fn place(rest: &str) -> &str {
        let end = rest
            .find(|c: char| c != ':' && !c.is_ascii_digit())
            .unwrap_or(rest.len());
        rest[..end].trim_end_matches(':')
    }
    message.split(file!()).skip(1).map(place).collect()
}

#[test]
fn a_second_child_of_the_same_type_is_rejected_at_the_caller() {
    let mut builder = Builder::new();
    attach_a_counter(&mut builder);
    // Another closure in another place that attaches the same child type to the same parent type.
    let (message, raised_at) = panic_of(|| attach_another_counter(&mut builder)).expect("a panic");
    let here = file!();
    assert!(
        message.starts_with("di: `u64` is already attached to `u32`: first at "),
        "{message}"
    );
    assert!(
        message.ends_with("so every mod attaches a type of its own"),
        "the message says what to do: {message}"
    );
    let places = places_in(&message);
    assert_eq!(places.len(), 2, "both call sites are named: {message}");
    assert_ne!(places[0], places[1], "the two call sites differ: {message}");
    assert!(
        raised_at.starts_with(here),
        "the panic is reported at the caller, not inside di: {raised_at}"
    );
    assert!(
        raised_at.ends_with(places[1]),
        "the panic is reported at the second call site: {raised_at}"
    );
    // Different child types on one parent, and one child type on different parents, are fine.
    builder.attach(|_, number: &mut u32| i64::from(*number));
    builder.attach(|_, number: &mut u16| u64::from(*number));
}

#[test]
fn a_registration_that_ran_twice_is_told_from_two_registrations() {
    let mut builder = Builder::new();
    attach_a_counter(&mut builder);
    // Another registration is rejected in between: the one on record stays the first.
    assert!(panic_of(|| attach_another_counter(&mut builder)).is_some());

    // The same `attach` call a second time: one place, and the message says what that means
    // instead of naming the place twice.
    let (again, raised_at) = panic_of(|| attach_a_counter(&mut builder)).expect("a panic");
    assert!(
        again.starts_with("di: `u64` is already attached to `u32` by this same call, at "),
        "{again}"
    );
    assert!(again.contains("the call ran twice"), "{again}");
    let places = places_in(&again);
    assert_eq!(places.len(), 1, "the one place is named once: {again}");
    assert!(
        raised_at.ends_with(places[0]),
        "the panic is reported at that call: {raised_at}"
    );

    // A registration function with `#[track_caller]` run twice: the two places that ran it,
    // and still one registration that ran twice.
    attach_a_tracked_counter(&mut builder);
    let (tracked, raised_at) =
        panic_of(|| attach_a_tracked_counter(&mut builder)).expect("a panic");
    assert!(
        tracked.starts_with("di: `i8` is already attached to `u32`: first at "),
        "{tracked}"
    );
    assert!(tracked.ends_with("run it once"), "{tracked}");
    let places = places_in(&tracked);
    assert_eq!(places.len(), 2, "the two callers are named: {tracked}");
    assert_ne!(places[0], places[1], "the two callers differ: {tracked}");
    assert!(
        raised_at.ends_with(places[1]),
        "the panic is reported at the second caller: {raised_at}"
    );

    // One call in a loop is one place as well.
    let mut builder = Builder::new();
    let (looped, _) = panic_of(|| {
        for step in [1u8, 2] {
            builder.attach(move |_, _: &mut u32| step);
        }
    })
    .expect("a panic");
    assert!(
        looped.contains("by this same call") && looped.contains("in a loop"),
        "{looped}"
    );
}

struct Tag(#[allow(dead_code)] u32);

/// A registration function with `#[track_caller]`, as code outside of plugins writes one.
#[track_caller]
fn register(builder: &mut Builder) {
    builder.attach(|_, _: &mut u32| Tag(1));
}

/// Another crate that attaches the same type.
#[track_caller]
fn register_other(builder: &mut Builder) {
    builder.attach(|_, _: &mut u32| Tag(2));
}

/// One registration function with the same child type in two places.
#[track_caller]
fn register_with_a_slip(builder: &mut Builder) {
    builder.attach(|_, _: &mut u32| Tag(3));
    builder.attach(|_, _: &mut u32| Tag(4));
}

/// One `attach` call that registers whatever constructor it is passed.
fn attach_tag<F>(builder: &mut Builder, constructor: F)
where
    F: Fn(Cx<'_>, &mut u32) -> Tag + Send + Sync + 'static,
{
    builder.attach(constructor);
}

/// One `attach` call in a generic function: its closure has a type of its own for every `T`.
fn register_sized<T: 'static>(builder: &mut Builder) {
    builder.attach(|_, _: &mut u32| Tag(size_of::<T>() as u32));
}

/// Runs the registration functions it is given. The calls are written by the macro, so
/// whatever they report at their caller, they report at the place where the macro is used.
macro_rules! register_each {
    ($builder:expr, $($register:path),+) => {
        $( $register($builder); )+
    };
}

fn message(f: impl FnOnce()) -> String {
    panic_of(f).expect("a panic").0
}

#[test]
fn one_registration_that_ran_twice_from_two_lines_is_told_to_run_once() {
    let mut builder = Builder::new();
    register(&mut builder);
    let twice = message(|| register(&mut builder));
    assert!(
        twice.contains(": first at ") && twice.contains(", again at "),
        "{twice}"
    );
    assert!(
        twice.ends_with(
            "both with the same constructor, as when one registration runs twice: run it once"
        ),
        "{twice}"
    );
}

#[test]
fn two_registrations_of_one_type_are_told_to_attach_types_of_their_own() {
    let mut builder = Builder::new();
    register(&mut builder);
    let other = message(|| register_other(&mut builder));
    assert!(
        other.contains(": first at ") && other.contains(", again at "),
        "{other}"
    );
    assert!(
        other.ends_with("so every mod attaches a type of its own"),
        "{other}"
    );
}

#[test]
fn two_attach_calls_in_one_tracked_function_are_not_one_call_that_ran_twice() {
    // Two constructors that report one place: the message lists the four ways to get there,
    // and ends with the advice for two mods.
    let one_place = |message: &str| {
        assert!(!message.contains("the call ran twice"), "{message}");
        assert!(
            message.contains("by another constructor that reports the same place"),
            "{message}"
        );
        assert!(
            message.contains(
                "two `attach` calls report it (both in one `#[track_caller]` registration \
                 function, or both reached through one macro call)"
            ),
            "{message}"
        );
        assert!(
            message.contains(
                "one `attach` call registers different constructors (it is passed them, or it \
                 is in a generic function that ran for different types)"
            ),
            "{message}"
        );
        assert!(
            message.ends_with("so every mod attaches a type of its own"),
            "{message}"
        );
        assert_eq!(places_in(message).len(), 1, "{message}");
    };

    // Two `attach` calls in one tracked registration function.
    let mut builder = Builder::new();
    one_place(&message(|| register_with_a_slip(&mut builder)));

    // The registrations of two mods, run by one macro call.
    let mut builder = Builder::new();
    one_place(&message(|| {
        register_each!(&mut builder, register, register_other);
    }));

    // One call that is passed both constructors.
    let mut builder = Builder::new();
    attach_tag(&mut builder, |_, _| Tag(5));
    one_place(&message(|| attach_tag(&mut builder, |_, _| Tag(6))));

    // One call in a generic function that ran for two types.
    let mut builder = Builder::new();
    register_sized::<u8>(&mut builder);
    one_place(&message(|| register_sized::<u64>(&mut builder)));
}

#[test]
fn one_registration_in_a_loop_is_one_call_that_ran_twice() {
    let mut builder = Builder::new();
    let looped = message(|| {
        for _ in 0..2 {
            register(&mut builder);
        }
    });
    assert!(
        looped.contains("by this same call, at ") && looped.contains("the call ran twice"),
        "{looped}"
    );
}

#[test]
fn constructors_that_share_a_type_are_taken_for_one_constructor() {
    fn first(_: Cx<'_>, _: &mut u32) -> Tag {
        Tag(7)
    }
    fn second(_: Cx<'_>, _: &mut u32) -> Tag {
        Tag(8)
    }

    // Passed as they are, two functions are two constructors.
    let mut builder = Builder::new();
    builder.attach(first);
    let functions = message(|| {
        builder.attach(second);
    });
    assert!(
        functions.ends_with("so every mod attaches a type of its own"),
        "{functions}"
    );

    // As function pointers they have one type, and nothing else tells them apart.
    let mut builder = Builder::new();
    let pointer: fn(Cx<'_>, &mut u32) -> Tag = first;
    builder.attach(pointer);
    let pointer: fn(Cx<'_>, &mut u32) -> Tag = second;
    let pointers = message(|| {
        builder.attach(pointer);
    });
    assert!(pointers.ends_with("run it once"), "{pointers}");

    // So does one function that two mods pass: a constructor that a crate exports for every
    // mod that wants a child made by `Default`.
    fn fresh<P, C: Default>(_: Cx<'_>, _: &mut P) -> C {
        C::default()
    }
    let mut builder = Builder::new();
    builder.attach(fresh::<u32, Vec<String>>);
    let shared = message(|| {
        builder.attach(fresh::<u32, Vec<String>>);
    });
    assert!(shared.ends_with("run it once"), "{shared}");
    // For another child type it is another function, and another child.
    builder.attach(fresh::<u32, String>);
}

#[test]
fn what_attach_returns_shows_the_types_it_was_attached_for() {
    let mut builder = Builder::new();
    let attached = builder.attach(|_, number: &mut u32| u64::from(*number));
    assert_eq!(
        format!("{attached:?}"),
        r#"Attached { parent: "u32", child: "u64", .. }"#
    );
}

#[test]
fn a_mod_of_a_scope_is_rejected_at_the_caller() {
    /// A scope kept in a type of its own is a parent like any other.
    struct Layer(Scope<Mid>);

    let mut builder = Builder::new();
    // `Mid` is what is passed to `create`; `Scope<Mid>` is what comes back and what rides along.
    let (message, raised_at) = panic_of(|| {
        builder.attach(|_, mid: &mut Scope<Mid>| Scope::child_count(mid));
    })
    .expect("a panic");
    assert_eq!(
        message,
        "di: a mod of `di::Scope<registration::Mid>` would never run: mods are registered for \
         the type that is passed to `Cx::create`, which is the parent type and not its scope"
    );
    assert!(
        raised_at.starts_with(file!()),
        "the panic is reported at the caller, not inside di: {raised_at}"
    );
    // A patch of a scope is as dead as a child of one.
    let patch = panic_of(|| {
        builder.attach(|_, _: &mut Scope<u8>| ());
    });
    assert!(patch.is_some());

    // Types that hold a scope are not scopes.
    builder.attach(|_, layer: &mut Layer| Scope::child_count(&layer.0));
    builder.attach(|_, maybe: &mut Option<Scope<Mid>>| maybe.is_some());
    let registry = builder.build();
    let cx = registry.cx();
    let trace = Trace::default();
    let layer = cx.create(Layer(cx.create(Mid(Noisy("mid", trace.clone())))));
    assert_eq!(Scope::child::<usize>(&layer), Some(&0));
    // A scope of a scope can still be created; it has no mods.
    assert_eq!(Scope::child_count(&cx.create(cx.create(7u8))), 0);
}

#[test]
fn a_depth_limit_of_zero_is_rejected_where_it_is_set() {
    let mut builder = Builder::new();
    let (message, raised_at) = panic_of(|| builder.max_depth(0)).expect("a panic");
    assert!(
        message.starts_with("di: Builder::max_depth(0) would make every create"),
        "{message}"
    );
    assert!(
        raised_at.starts_with(file!()),
        "the panic is reported at the caller, not inside di: {raised_at}"
    );

    // One level is the least: a create is not nested in anything, a create inside it is.
    builder.max_depth(1);
    builder.attach(|cx, countdown: &mut Countdown| {
        (countdown.0 > 0).then(|| cx.create(Countdown(countdown.0 - 1)))
    });
    let registry = builder.build();
    let cx = registry.cx();
    assert_eq!(Scope::child_count(&cx.create(Countdown(0))), 1);
    let (message, _) = panic_of(|| cx.create(Countdown(1))).expect("a panic");
    assert!(
        message.starts_with(
            "di: creating `registration::Countdown` inside 1 nested creates and emits"
        ),
        "{message}"
    );
}
