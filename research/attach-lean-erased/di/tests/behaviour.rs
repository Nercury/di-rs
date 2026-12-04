//! Behaviour of `di` on small made-up types. The editor scenario in `app` checks the same things
//! across crates.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Builder, Scope};

type Events = Rc<RefCell<Vec<String>>>;

/// Records its drop.
struct Noisy(&'static str, Events);

impl Drop for Noisy {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("drop {}", self.0));
    }
}

struct Parent(#[allow(dead_code)] Noisy);
struct Mid(#[allow(dead_code)] Noisy);

fn taken(events: &Events) -> Vec<String> {
    std::mem::take(&mut *events.borrow_mut())
}

#[test]
fn a_patch_changes_the_parent_and_keeps_nothing() {
    let mut builder = Builder::new();
    builder.attach(|_, number: &mut u32| *number += 1);
    builder.attach(|_, number: &mut u32| *number *= 10);
    let scope = builder.build().create(1u32);
    assert_eq!(*scope, 20);
    assert_eq!(scope.child_count(), 0);
    assert_eq!(size_of::<Scope<u32>>(), 24);
}

#[test]
fn a_type_without_mods_gets_a_bare_scope() {
    let mut builder = Builder::new();
    builder.attach(|_, number: &mut u32| *number += 1);
    let registry = builder.build();
    let scope = registry.create("text");
    assert_eq!(*scope, "text");
    assert_eq!(scope.child_count(), 0);
}

#[test]
fn children_drop_newest_first_and_the_parent_last() {
    let events = Events::default();
    let mut builder = Builder::new();
    // Three closure expressions: one expression registered three times would be one constructor
    // type, which `attach` rejects.
    builder.attach({
        let events = events.clone();
        move |_, _: &mut Parent| Noisy("first", events.clone())
    });
    builder.attach({
        let events = events.clone();
        move |_, _: &mut Parent| Noisy("second", events.clone())
    });
    builder.attach({
        let events = events.clone();
        move |_, _: &mut Parent| Noisy("third", events.clone())
    });
    let registry = builder.build();
    drop(registry.create(Parent(Noisy("parent", events.clone()))));
    assert_eq!(taken(&events), ["drop third", "drop second", "drop first", "drop parent"]);
}

#[test]
fn a_nested_scope_dies_inside_its_parent_scope() {
    let events = Events::default();
    let mut builder = Builder::new();
    builder.attach({
        let events = events.clone();
        move |cx, _: &mut Parent| cx.create(Mid(Noisy("mid", events.clone())))
    });
    builder.attach({
        let events = events.clone();
        move |_, _: &mut Mid| Noisy("leaf", events.clone())
    });
    builder.attach({
        let events = events.clone();
        move |_, _: &mut Parent| Noisy("sibling", events.clone())
    });
    let registry = builder.build();
    let scope = registry.create(Parent(Noisy("parent", events.clone())));
    assert_eq!(scope.child::<Scope<Mid>>().map(Scope::child_count), Some(1));
    drop(scope);
    assert_eq!(taken(&events), ["drop sibling", "drop leaf", "drop mid", "drop parent"]);
}

#[test]
fn a_panicking_constructor_unwinds_what_was_built() {
    let events = Events::default();
    let mut builder = Builder::new();
    builder.attach({
        let events = events.clone();
        move |_, _: &mut Parent| Noisy("first", events.clone())
    });
    builder.attach(|_, _: &mut Parent| -> Noisy { panic!("constructor failed") });
    let registry = builder.build();
    let result = catch_unwind(AssertUnwindSafe(|| registry.create(Parent(Noisy("parent", events.clone())))));
    assert!(result.is_err());
    assert_eq!(taken(&events), ["drop first", "drop parent"]);
    // The registry holds no state about creates in progress.
    assert_eq!(registry.create(7u8).child_count(), 0);
}

#[test]
fn children_are_reachable_by_type() {
    let mut builder = Builder::new();
    builder.attach(|_, text: &mut String| text.len());
    builder.attach(|_, _: &mut String| 'x');
    builder.attach(|_, _: &mut String| 'y');
    let mut scope = builder.build().create("four".to_string());
    assert_eq!(scope.child::<usize>(), Some(&4));
    assert_eq!(scope.child::<char>(), Some(&'y'), "of two children of one type, the one attached last is found");
    assert_eq!(scope.child::<u8>(), None);
    *scope.child_mut::<usize>().unwrap() += 1;
    assert_eq!(scope.child::<usize>(), Some(&5));
    assert_eq!(scope.child_count(), 3);
    assert_eq!(format!("{scope:?}"), r#"Scope { parent: "four", children: 3 }"#);
}

#[test]
fn a_zero_sized_child_is_kept_only_if_it_has_drop_glue() {
    struct Marker;
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {}
    }
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut u8| Marker);
    builder.attach(|_, _: &mut u8| Guard);
    let scope = builder.build().create(0u8);
    assert_eq!(scope.child_count(), 1);
    assert!(scope.child::<Guard>().is_some());
    assert!(scope.child::<Marker>().is_none());
}

#[test]
fn into_parent_drops_the_children_first() {
    let events = Events::default();
    let mut builder = Builder::new();
    builder.attach({
        let events = events.clone();
        move |_, _: &mut Parent| Noisy("child", events.clone())
    });
    let parent = builder.build().create(Parent(Noisy("parent", events.clone()))).into_parent();
    assert_eq!(taken(&events), ["drop child"]);
    drop(parent);
    assert_eq!(taken(&events), ["drop parent"]);
}

fn register_twice(builder: &mut Builder) {
    builder.attach(|_, number: &mut u32| *number += 1);
}

#[test]
#[should_panic(expected = "is already registered as a mod of `u32`")]
fn the_same_constructor_cannot_be_registered_twice() {
    let mut builder = Builder::new();
    register_twice(&mut builder);
    register_twice(&mut builder);
}

#[test]
fn a_recursion_that_ends_is_fine_and_one_that_does_not_panics() {
    struct Countdown(u32);
    struct Forever;
    let mut builder = Builder::new();
    builder.max_depth(8);
    builder.attach(|cx, countdown: &mut Countdown| (countdown.0 > 0).then(|| cx.create(Countdown(countdown.0 - 1))));
    builder.attach(|cx, _: &mut Forever| cx.create(Forever));
    let registry = builder.build();

    // Eight creates with mods nested inside each other is the limit; the ninth panics.
    assert!(catch_unwind(AssertUnwindSafe(|| registry.create(Countdown(7)))).is_ok());
    assert!(catch_unwind(AssertUnwindSafe(|| registry.create(Countdown(8)))).is_err());
    let message = catch_unwind(AssertUnwindSafe(|| registry.create(Forever)))
        .err()
        .and_then(|payload| payload.downcast::<String>().ok());
    assert!(message.is_some_and(|message| message.contains("Forever") && message.contains("max_depth")));
}
