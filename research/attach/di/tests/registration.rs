//! What `di` rejects while mods are registered, each with a panic that is reported at the
//! caller: a second child of a type for one parent type, a mod of a scope, and a depth limit of
//! zero.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::panic_of;
use di::{Builder, Scope};

type Trace = Rc<RefCell<Vec<String>>>;

/// Records its drop.
struct Noisy(&'static str, Trace);

impl Drop for Noisy {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("drop {}", self.0));
    }
}

struct Mid(#[allow(dead_code)] Noisy);

struct Countdown(u32);

fn attach_a_counter(builder: &mut Builder) {
    builder.attach(|_, number: &mut u32| u64::from(*number));
}

fn attach_another_counter(builder: &mut Builder) {
    builder.attach(|_, number: &mut u32| u64::from(*number) + 1);
}

/// A registration function as the crate docs recommend it: the places `di` reports are those
/// of its callers.
#[track_caller]
fn attach_a_tracked_counter(builder: &mut Builder) {
    builder.attach(|_, number: &mut u32| i8::try_from(*number).unwrap_or(i8::MAX));
}

/// The places of this file that `message` names, in order, each as `:line:column`.
fn places_in(message: &str) -> Vec<&str> {
    fn place(rest: &str) -> &str {
        let end = rest.find(|c: char| c != ':' && !c.is_ascii_digit()).unwrap_or(rest.len());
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
    assert!(message.starts_with("di: `u64` is already attached to `u32`: first at "), "{message}");
    assert!(message.ends_with("so every mod attaches a type of its own"), "the message says what to do: {message}");
    let places = places_in(&message);
    assert_eq!(places.len(), 2, "both call sites are named: {message}");
    assert_ne!(places[0], places[1], "the two call sites differ: {message}");
    assert!(raised_at.starts_with(here), "the panic is reported at the caller, not inside di: {raised_at}");
    assert!(raised_at.ends_with(places[1]), "the panic is reported at the second call site: {raised_at}");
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
    assert!(again.starts_with("di: `u64` is already attached to `u32` by this same call, at "), "{again}");
    assert!(again.contains("the call ran twice"), "{again}");
    let places = places_in(&again);
    assert_eq!(places.len(), 1, "the one place is named once: {again}");
    assert!(raised_at.ends_with(places[0]), "the panic is reported at that call: {raised_at}");

    // A registration function with `#[track_caller]` run twice: the two places that ran it.
    attach_a_tracked_counter(&mut builder);
    let (tracked, raised_at) = panic_of(|| attach_a_tracked_counter(&mut builder)).expect("a panic");
    assert!(tracked.starts_with("di: `i8` is already attached to `u32`: first at "), "{tracked}");
    let places = places_in(&tracked);
    assert_eq!(places.len(), 2, "the two callers are named: {tracked}");
    assert_ne!(places[0], places[1], "the two callers differ: {tracked}");
    assert!(raised_at.ends_with(places[1]), "the panic is reported at the second caller: {raised_at}");

    // One call in a loop is one place as well.
    let mut builder = Builder::new();
    let (looped, _) = panic_of(|| {
        for step in [1u8, 2] {
            builder.attach(move |_, _: &mut u32| step);
        }
    })
    .expect("a panic");
    assert!(looped.contains("by this same call") && looped.contains("in a loop"), "{looped}");
}

#[test]
fn a_mod_of_a_scope_is_rejected_at_the_caller() {
    /// A scope kept in a type of its own is a parent like any other.
    struct Layer(Scope<Mid>);

    let mut builder = Builder::new();
    // `Mid` is what is passed to `create`; `Scope<Mid>` is what comes back and what rides along.
    let (message, raised_at) = panic_of(|| {
        builder.attach(|_, mid: &mut Scope<Mid>| mid.child_count());
    })
    .expect("a panic");
    assert_eq!(
        message,
        "di: a mod of `di::Scope<registration::Mid>` would never run: mods are registered for the type that is passed to \
         `Cx::create`, which is the parent type and not its scope"
    );
    assert!(raised_at.starts_with(file!()), "the panic is reported at the caller, not inside di: {raised_at}");
    // A patch of a scope is as dead as a child of one.
    let patch = panic_of(|| {
        builder.attach(|_, _: &mut Scope<u8>| ());
    });
    assert!(patch.is_some());

    // Types that hold a scope are not scopes.
    builder.attach(|_, layer: &mut Layer| layer.0.child_count());
    builder.attach(|_, maybe: &mut Option<Scope<Mid>>| maybe.is_some());
    let registry = builder.build();
    let cx = registry.cx();
    let trace = Trace::default();
    let layer = cx.create(Layer(cx.create(Mid(Noisy("mid", trace.clone())))));
    assert_eq!(layer.child::<usize>(), Some(&0));
    // A scope of a scope can still be created; it has no mods.
    assert_eq!(cx.create(cx.create(7u8)).child_count(), 0);
}

#[test]
fn a_depth_limit_of_zero_is_rejected_where_it_is_set() {
    let mut builder = Builder::new();
    let (message, raised_at) = panic_of(|| builder.max_depth(0)).expect("a panic");
    assert!(message.starts_with("di: Builder::max_depth(0) would make every create"), "{message}");
    assert!(raised_at.starts_with(file!()), "the panic is reported at the caller, not inside di: {raised_at}");

    // One level is the least: a create is not nested in anything, a create inside it is.
    builder.max_depth(1);
    builder.attach(|cx, countdown: &mut Countdown| (countdown.0 > 0).then(|| cx.create(Countdown(countdown.0 - 1))));
    let registry = builder.build();
    let cx = registry.cx();
    assert_eq!(cx.create(Countdown(0)).child_count(), 1);
    let (message, _) = panic_of(|| cx.create(Countdown(1))).expect("a panic");
    assert!(
        message.starts_with("di: creating `registration::Countdown` inside 1 nested creates and emits"),
        "{message}"
    );
}
