//! What a panic leaves behind: nothing.
//!
//! A constructor that panics, a child that panics while it is dropped and the panic of the depth
//! limit all unwind through scopes that are half built or half dropped, some of them nested in
//! others. Every value that was made is dropped, in order, and the registry goes on as before.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use common::{Noisy, Trace, panic_of};
use di::{Builder, Scope};

/// Makes values that record their drop in one trace, and counts them.
#[derive(Clone, Default)]
struct Factory {
    trace: Trace,
    made: Arc<AtomicUsize>,
}

impl Factory {
    fn noisy(&self, name: &'static str) -> Noisy {
        self.made.fetch_add(1, Ordering::Relaxed);
        Noisy(name, self.trace.clone())
    }

    fn made(&self) -> usize {
        self.made.load(Ordering::Relaxed)
    }
}

/// Records its drop and then panics.
struct Bomb(Noisy);

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("{} panicked while it was dropped", self.0.0);
    }
}

/// A parent whose mod creates an [`Inner`], and that parent.
struct Outer(#[allow(dead_code)] Noisy);
struct Inner(#[allow(dead_code)] Noisy);

/// A child type per number: a parent has one child of a type.
struct Kid<const N: usize>(#[allow(dead_code)] Noisy);

/// A parent whose mod always creates the same parent type again: a cycle.
struct Ouroboros(#[allow(dead_code)] Noisy);

/// A parent whose mod creates the same parent type again while `depth` lasts.
struct Folder {
    depth: u32,
}

#[test]
fn a_constructor_panic_in_a_nested_parent_unwinds_both_scopes() {
    let factory = Factory::default();
    let mut builder = Builder::new();
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Outer| Kid::<1>(factory.noisy("outer child"))
    });
    builder.attach({
        let factory = factory.clone();
        move |cx, _: &mut Outer| cx.create(Inner(factory.noisy("inner")))
    });
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Outer| Kid::<3>(factory.noisy("never"))
    });
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Inner| Kid::<1>(factory.noisy("inner child"))
    });
    builder.attach(|_, _: &mut Inner| -> u64 { panic!("a mod of the inner parent failed") });
    let registry = builder.build();
    let cx = registry.cx();

    // A panic two creates deep: a mod of the outer parent creates the inner one, whose second
    // mod panics.
    let (message, _) = panic_of(|| cx.create(Outer(factory.noisy("outer")))).expect("a panic");
    assert_eq!(message, "a mod of the inner parent failed");
    assert_eq!(
        factory.trace.take(),
        [
            "drop inner child",
            "drop inner",
            "drop outer child",
            "drop outer"
        ]
    );
    assert_eq!(factory.made(), 4, "the mod after the failed one never ran");
}

#[test]
fn failed_creates_leave_nothing_behind_and_the_registry_goes_on() {
    struct Fragile(#[allow(dead_code)] Noisy);

    let factory = Factory::default();
    let fail = Arc::new(AtomicBool::new(true));
    let mut builder = Builder::new();
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Fragile| Kid::<1>(factory.noisy("first"))
    });
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Fragile| Kid::<2>(factory.noisy("second"))
    });
    builder.attach({
        let (factory, fail) = (factory.clone(), fail.clone());
        move |_, _: &mut Fragile| {
            if fail.load(Ordering::Relaxed) {
                panic!("the third constructor failed");
            }
            Kid::<3>(factory.noisy("third"))
        }
    });
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Fragile| Kid::<4>(factory.noisy("fourth"))
    });
    let registry = builder.build();
    let cx = registry.cx();

    for _ in 0..1000 {
        assert!(panic_of(|| cx.create(Fragile(factory.noisy("parent")))).is_some());
    }
    // A parent and two children per failed create, and every one of them was dropped.
    assert_eq!(factory.made(), 3000);
    assert_eq!(factory.trace.take().len(), 3000);

    // The registry keeps no state about creates in progress: the next create is a full one.
    fail.store(false, Ordering::Relaxed);
    let scope = cx.create(Fragile(factory.noisy("parent")));
    assert_eq!(Scope::child_count(&scope), 4);
    drop(scope);
    assert_eq!(
        factory.trace.take(),
        [
            "drop fourth",
            "drop third",
            "drop second",
            "drop first",
            "drop parent"
        ]
    );
}

#[test]
fn a_destructor_panic_in_a_nested_scope_still_drops_everything_in_order() {
    let factory = Factory::default();
    let mut builder = Builder::new();
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Outer| Kid::<1>(factory.noisy("first"))
    });
    builder.attach({
        let factory = factory.clone();
        move |cx, _: &mut Outer| cx.create(Inner(factory.noisy("inner")))
    });
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Outer| Kid::<3>(factory.noisy("last"))
    });
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Inner| Kid::<1>(factory.noisy("inner first"))
    });
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Inner| Bomb(factory.noisy("inner bomb"))
    });
    builder.attach({
        let factory = factory.clone();
        move |_, _: &mut Inner| Kid::<3>(factory.noisy("inner last"))
    });
    let registry = builder.build();
    let cx = registry.cx();
    // The panic starts in the middle of the nested scope. The unwind drops the rest of that
    // scope and its parent, then goes on with the scope around it.
    let expected = [
        "drop last",
        "drop inner last",
        "drop inner bomb",
        "drop inner first",
        "drop inner",
        "drop first",
        "drop outer",
    ];

    let scope = cx.create(Outer(factory.noisy("outer")));
    let (message, _) = panic_of(|| drop(scope)).expect("a panic");
    assert_eq!(message, "inner bomb panicked while it was dropped");
    assert_eq!(factory.trace.take(), expected);

    let scope = cx.create(Outer(factory.noisy("outer")));
    assert!(panic_of(|| Scope::into_parent(scope)).is_some());
    assert_eq!(factory.trace.take(), expected);
    assert_eq!(factory.made(), 14);
}

#[test]
fn the_depth_limit_unwinds_every_scope_that_was_built_on_the_way_down() {
    let factory = Factory::default();
    let mut builder = Builder::new();
    builder.attach({
        let factory = factory.clone();
        move |cx, _: &mut Ouroboros| cx.create(Ouroboros(factory.noisy("ouroboros")))
    });
    builder.attach(|cx, folder: &mut Folder| {
        let depth = folder.depth.checked_sub(1)?;
        Some(cx.create(Folder { depth }))
    });
    let registry = builder.build();
    let cx = registry.cx();

    let (message, _) =
        panic_of(|| cx.create(Ouroboros(factory.noisy("ouroboros")))).expect("a panic");
    assert!(
        message.starts_with("di: creating `panics::Ouroboros` inside 64 nested creates and emits"),
        "{message}"
    );
    // The first parent and one more per level of the default limit, all dropped by the unwind.
    assert_eq!(factory.made(), 65);
    assert_eq!(factory.trace.take().len(), 65);

    // The registry is as usable as before, also for a recursion that ends.
    let root = cx.create(Folder { depth: 5 });
    let mut folders = 1;
    let mut folder = &root;
    while let Some(Some(below)) = Scope::child::<Option<Scope<Folder>>>(folder) {
        folders += 1;
        folder = below;
    }
    assert_eq!(folders, 6);
}
