//! The sentences that the fix round added to the docs of the crate, against behaviour.
//!
//! Every test quotes the sentence it is about. A test that passes shows what the crate does; a
//! test whose name starts with `beyond_` shows something the quoted sentence rules out, or does
//! not cover, and that happens all the same.

use std::cell::{Cell, RefCell};
use std::panic::{self, AssertUnwindSafe, RefUnwindSafe, UnwindSafe};
use std::rc::{Rc, Weak};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use di::{Builder, Children, Cx, Event, EventMut, Registry, Scope};

/// Runs `f` with the panic message silenced and returns the message if it panicked. One at a
/// time: the panic hook is shared by every thread of the test binary.
fn panic_of<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _quiet = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    panic::set_hook(hook);
    result.map_err(|payload| match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload.downcast::<&str>().map(|message| message.to_string()).unwrap_or_default(),
    })
}

// ------------------------------------------------------------- what a hook is handed

/// Guarantees: "`di` never hands it the scope. Unless the arguments lend the scope, a hook can
/// therefore neither read the child of another mod nor emit on the scope that is calling it".
/// `Cx::emit`: "It can emit on it again only if `args` lend it the scope".
///
/// The arguments are not the only thing a hook is handed. A parent that keeps a handle to its
/// own scope lends the scope to every hook, of every event, with arguments that lend nothing.
#[test]
fn beyond_a_hook_reaches_its_scope_through_a_handle_the_parent_keeps() {
    struct Window {
        /// The scope this window is the parent of, once it exists.
        me: Weak<Scope<Window>>,
    }
    /// A shared event whose arguments lend no scope: how often the hook is to emit again, and
    /// what it saw.
    struct Paint;
    impl Event for Paint {
        type Parent = Window;
        type Args<'a> = (u32, Vec<String>);
    }
    struct Secret(u32);
    struct Painter;

    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| Secret(42));
    builder.attach(|_, _: &mut Window| Painter).on::<Paint>(|cx, window, _, args| {
        let scope = window.me.upgrade().expect("the scope is alive while it emits");
        // The child of another mod.
        let secret = Scope::child::<Secret>(&scope).map(|secret| secret.0);
        args.1.push(format!("{secret:?} at depth {}", cx.depth()));
        // An emit on the scope that is calling this hook.
        if args.0 > 0 {
            args.0 -= 1;
            cx.emit::<Paint>(&scope, args);
        }
    });
    let registry = builder.build();
    let cx = registry.cx();
    let window: Rc<Scope<Window>> = Rc::new_cyclic(|me| cx.create(Window { me: me.clone() }));

    let mut args = (2, Vec::new());
    cx.emit::<Paint>(&window, &mut args);
    assert_eq!(args.1, ["Some(42) at depth 1", "Some(42) at depth 2", "Some(42) at depth 3"]);

    // It is bounded like the route through the arguments: by the depth limit.
    let mut args = (u32::MAX, Vec::new());
    let message = panic_of(|| cx.emit::<Paint>(&window, &mut args)).expect_err("the limit");
    assert!(message.contains("::Paint` inside 64 nested creates and emits"), "{message}");
    assert_eq!(args.1.len(), 64);
}

/// The same through the hook's own child: the constructor copies the handle out of the parent.
#[test]
fn beyond_a_hook_reaches_its_scope_through_its_own_child() {
    struct Window {
        me: Weak<Scope<Window>>,
    }
    struct Paint;
    impl Event for Paint {
        type Parent = Window;
        type Args<'a> = Option<u32>;
    }
    struct Secret(u32);
    struct Spy(Weak<Scope<Window>>);

    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| Secret(7));
    builder.attach(|_, window: &mut Window| Spy(window.me.clone())).on::<Paint>(|_, _, spy, found| {
        let scope = spy.0.upgrade().expect("alive");
        *found = Scope::child::<Secret>(&scope).map(|secret| secret.0);
    });
    let registry = builder.build();
    let cx = registry.cx();
    let window = Rc::new_cyclic(|me| cx.create(Window { me: me.clone() }));
    let mut found = None;
    cx.emit::<Paint>(&window, &mut found);
    assert_eq!(found, Some(7));
}

/// The same with nothing in the parent, the child or the arguments: the app keeps its scopes
/// where every function of the thread finds them.
#[test]
fn beyond_a_hook_reaches_its_scope_through_a_thread_local() {
    struct Window;
    struct Paint;
    impl Event for Paint {
        type Parent = Window;
        type Args<'a> = Option<u32>;
    }
    struct Secret(u32);
    thread_local! {
        static CURRENT: RefCell<Option<Rc<Scope<Window>>>> = const { RefCell::new(None) };
    }

    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| Secret(9));
    builder.on::<Paint>(|_, _, found| {
        let scope = CURRENT.with(|current| current.borrow().clone()).expect("set by the app");
        *found = Scope::child::<Secret>(&scope).map(|secret| secret.0);
    });
    let registry = builder.build();
    let cx = registry.cx();
    let window = Rc::new(cx.create(Window));
    CURRENT.set(Some(window.clone()));
    let mut found = None;
    cx.emit::<Paint>(&window, &mut found);
    CURRENT.set(None);
    assert_eq!(found, Some(9));
}

/// `Cx::emit_mut`: "The scope is borrowed exclusively while the hooks run, so `args` cannot lend
/// it to them: the hooks of an exclusive event do not get at the scope they run for."
///
/// That holds for a handle the parent keeps as well. `&mut Scope` out of an `Rc` needs a
/// `RefCell`, and the cell refuses the hook while the emit holds the scope.
#[test]
fn a_hook_of_an_exclusive_event_does_not_get_at_its_scope_through_a_handle_either() {
    struct Window {
        me: Weak<RefCell<Scope<Window>>>,
    }
    struct Resize;
    impl EventMut for Resize {
        type Parent = Window;
        type Args<'a> = Vec<&'static str>;
    }

    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| 1u8).on_mut::<Resize>(|_, window, _, seen| {
        let cell = window.me.upgrade().expect("alive");
        seen.push(if cell.try_borrow().is_ok() { "the hook borrowed its scope" } else { "refused" });
    });
    let registry = builder.build();
    let cx = registry.cx();
    let window = Rc::new_cyclic(|me| RefCell::new(cx.create(Window { me: me.clone() })));
    let mut seen = Vec::new();
    cx.emit_mut::<Resize>(&mut window.borrow_mut(), &mut seen);
    assert_eq!(seen, ["refused"]);
    // A plain `Rc<Scope>` with a `Weak` to itself never yields `&mut Scope` at all.
    struct Other {
        _me: Weak<Scope<Other>>,
    }
    let mut other = Rc::new_cyclic(|me| cx.create(Other { _me: me.clone() }));
    assert!(Rc::get_mut(&mut other).is_none());
}

/// Not checked: "with `type Args<'a> = &'a Scope<P>`, or a struct that has such a field, the
/// emitter lends every hook the scope the event is emitted on. A hook that is lent it finds the
/// children of all mods with `Scope::child` and can emit on the scope again. Every such emit
/// nests one level, so a hook that does it each time it runs ends at the depth limit."
#[test]
fn the_arguments_of_a_shared_event_lend_the_scope() {
    struct Board;
    struct Look;
    impl Event for Look {
        type Parent = Board;
        type Args<'a> = &'a Scope<Board>;
    }
    struct First(u8);
    struct Second(u8);
    static RUNS: AtomicU32 = AtomicU32::new(0);
    static SUM: AtomicU32 = AtomicU32::new(0);

    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Board| First(1)).on::<Look>(|_, _, _, board| {
        let scope: &Scope<Board> = board;
        let other = Scope::child::<Second>(scope).map_or(0, |second| second.0);
        SUM.fetch_add(u32::from(other), Relaxed);
    });
    builder.attach(|_, _: &mut Board| Second(2)).on::<Look>(|cx, _, _, board| {
        let scope: &Scope<Board> = board;
        let other = Scope::child::<First>(scope).map_or(0, |first| first.0);
        SUM.fetch_add(u32::from(other), Relaxed);
        if RUNS.fetch_add(1, Relaxed) < 3 {
            cx.emit::<Look>(scope, board);
        }
    });
    let registry = builder.build();
    let cx = registry.cx();
    let board = cx.create(Board);
    cx.emit::<Look>(&board, &mut &board);
    // Four emits, each ran both hooks: 4 x (2 + 1).
    assert_eq!((RUNS.load(Relaxed), SUM.load(Relaxed)), (4, 12));
}

// ----------------------------------------------------------------- method calls

#[derive(Clone, Debug, PartialEq)]
struct Tally {
    count: u32,
}

fn tally_scope(registry: &Registry) -> Scope<Tally> {
    registry.cx().create(Tally { count: 3 })
}

fn tally_registry() -> Registry {
    let mut builder = Builder::new();
    builder.attach(|_, tally: &mut Tally| tally.count);
    builder.build()
}

/// The base-crate role: "So `scope.clone()` clones the parent alone, without children".
/// True where the scope is held by value or through `&mut`.
#[test]
fn clone_on_a_scope_held_by_value_or_exclusively_clones_the_parent() {
    let registry = tally_registry();
    let mut scope = tally_scope(&registry);
    let bare: Tally = scope.clone();
    assert_eq!(bare, Tally { count: 3 });
    let exclusive: &mut Scope<Tally> = &mut scope;
    let bare: Tally = exclusive.clone();
    assert_eq!(bare, Tally { count: 3 });
}

/// The same sentence, through `&Scope<P>`, which is how the behaviour of a shared event holds
/// its scope (`fn render(window: &Scope<Window>, cx: Cx<'_>)`). There `scope.clone()` is not the
/// parent's `clone`: `Scope` is not `Clone`, a reference is, and the reference answers first.
/// What comes back is the same `&Scope<P>`, children and all, and nothing was cloned.
#[test]
// `noop_method_call` is the lint that says so, a warning by default: "call to `.clone()` on a
// reference in this situation does nothing". The binding is kept to show its type.
#[allow(noop_method_call, clippy::let_and_return)]
fn beyond_clone_through_a_shared_reference_copies_the_reference() {
    let registry = tally_registry();
    let scope = tally_scope(&registry);

    fn through(scope: &Scope<Tally>) -> &Scope<Tally> {
        // Without an annotation this binding is a `&Scope<Tally>`.
        let copy = scope.clone();
        copy
    }
    let copy = through(&scope);
    assert!(std::ptr::eq(copy, &scope), "the copy is the scope itself");
    assert_eq!(Scope::child_count(copy), 1, "and it has the children");

    // `to_owned` goes the same way.
    fn owned(scope: &Scope<Tally>) -> &Scope<Tally> {
        scope.to_owned()
    }
    assert!(std::ptr::eq(owned(&scope), &scope));

    // What does clone the parent through a shared reference.
    fn parent(scope: &Scope<Tally>) -> Tally {
        Tally::clone(scope)
    }
    assert_eq!(parent(&scope), Tally { count: 3 });
    assert_eq!((*scope).clone(), Tally { count: 3 });
}

/// "a method that takes the parent by value needs the parent taken out first, unless the parent
/// is `Copy`".
#[test]
fn a_by_value_method_of_a_copy_parent_is_called_through_the_scope() {
    #[derive(Clone, Copy)]
    struct Token(u32);
    impl Token {
        fn finish(self) -> u32 {
            self.0
        }
    }
    let registry = Builder::new().build();
    let scope = registry.cx().create(Token(5));
    assert_eq!(scope.finish(), 5);
    assert_eq!(Scope::into_parent(scope).finish(), 5);
}

/// "what can still answer before the parent is a method of a trait that is implemented for the
/// scope, where that trait is imported: `Debug::fmt`, `Deref::deref` and what the standard
/// library implements for every type, `Into::into` or `Borrow::borrow`."
#[test]
#[allow(clippy::useless_conversion)] // the conversion to itself is what is shown
fn trait_methods_of_the_scope_answer_before_the_parent_where_the_trait_is_imported() {
    struct Name(&'static str);
    impl Name {
        fn borrow(&self) -> &'static str {
            self.0
        }
        fn type_id(&self) -> &'static str {
            "the parent's"
        }
    }
    let registry = Builder::new().build();
    let scope = registry.cx().create(Name("n"));
    // Not imported: the parent's.
    assert_eq!(scope.borrow(), "n");
    assert_eq!(scope.type_id(), "the parent's");
    {
        use std::any::{Any, TypeId};
        use std::borrow::Borrow;
        let borrowed: &Scope<Name> = scope.borrow();
        assert_eq!(borrowed.0, "n");
        assert_eq!(scope.type_id(), TypeId::of::<Scope<Name>>());
    }
    // `Into` is in the prelude, so it is always imported: `into` is the scope's.
    let same: Scope<Name> = scope.into();
    assert_eq!(same.0, "n");
}

// ----------------------------------------------------------------- Children

/// `Children`: "a child found here can be used next to the parent where `Scope::parts` was
/// called, but it cannot be returned from that function together with the parent."
#[test]
fn a_child_is_used_next_to_the_parent_where_parts_was_called() {
    let registry = tally_registry();
    let mut scope = tally_scope(&registry);
    let (tally, mut children) = Scope::parts(&mut scope);
    let child = children.get_mut::<u32>().expect("attached");
    tally.count += 1;
    *child += tally.count;
    assert_eq!((scope.count, Scope::child::<u32>(&scope)), (4, Some(&7)));
}

/// The same sentence. A function does return the parent and a child together, both mutable, if
/// it leaks the handle: `Children<'a>` holds `&'a mut`, so a leaked handle lends for all of
/// `'a`. It costs the 8 bytes of the handle on every call.
#[test]
fn beyond_a_leaked_handle_returns_the_parent_and_a_child_together() {
    fn both(scope: &mut Scope<Tally>) -> (&mut Tally, Option<&mut u32>) {
        let (tally, children) = Scope::parts(scope);
        let children: &mut Children<'_> = Box::leak(Box::new(children));
        (tally, children.get_mut::<u32>())
    }
    let registry = tally_registry();
    let mut scope = tally_scope(&registry);
    let (tally, child) = both(&mut scope);
    tally.count = 10;
    *child.expect("attached") = 20;
    assert_eq!((scope.count, Scope::child::<u32>(&scope)), (10, Some(&20)));
}

/// The two impls the round added.
#[test]
fn attached_and_children_print_what_the_report_states() {
    let mut builder = Builder::new();
    let attached = builder.attach(|_, number: &mut u32| u64::from(*number));
    assert_eq!(format!("{attached:?}"), r#"Attached { parent: "u32", child: "u64", .. }"#);
    builder.attach(|_, _: &mut u32| 1u8);
    builder.attach(|_, _: &mut u32| 1u16);
    let registry = builder.build();
    let mut scope = registry.cx().create(7u32);
    let (_, children) = Scope::parts(&mut scope);
    assert_eq!(format!("{children:?}"), "Children { len: 3 }");
    assert_eq!(format!("{scope:?}"), "Scope { parent: 7, children: 3 }");
}

// ----------------------------------------------------------------- panics

/// Guarantees: "Going on after a panic takes `AssertUnwindSafe` around what runs under
/// `catch_unwind`. Neither a `Cx` nor a `Scope` is `UnwindSafe` ... The wrapper asserts that
/// nothing is left broken. For `di` itself the three points above say so."
///
/// One registry and one scope through all three: a constructor that panics, a hook that
/// panics, a destructor that panics.
#[test]
fn a_registry_and_a_scope_go_on_after_each_kind_of_panic() {
    struct Doc {
        fail: bool,
    }
    struct Edit;
    impl EventMut for Edit {
        type Parent = Doc;
        type Args<'a> = (bool, u32);
    }
    struct Count(u32);
    struct Bomb(bool);
    impl Drop for Bomb {
        fn drop(&mut self) {
            if self.0 && !std::thread::panicking() {
                panic!("the bomb");
            }
        }
    }

    let mut builder = Builder::new();
    builder.on_mut::<Edit>(|_, _, args| {
        args.1 += 1;
        if args.0 {
            panic!("the hook");
        }
    });
    builder.attach(|_, _: &mut Doc| Count(0)).on_mut::<Edit>(|_, _, count, args| {
        count.0 += 1;
        args.1 += 1;
    });
    builder.attach(|_, doc: &mut Doc| {
        if doc.fail {
            panic!("the constructor");
        }
        Bomb(false)
    });
    let registry = builder.build();
    let cx = registry.cx();

    // A constructor panics: the registry stays usable.
    let message = panic_of(|| cx.create(Doc { fail: true })).err();
    assert_eq!(message.as_deref(), Some("the constructor"));
    let mut doc = cx.create(Doc { fail: false });

    // A hook panics: the hooks after it do not run, and the scope stays usable.
    let mut args = (true, 0);
    let message = panic_of(|| cx.emit_mut::<Edit>(&mut doc, &mut args)).err();
    assert_eq!((message.as_deref(), args.1), (Some("the hook"), 1));
    assert_eq!(Scope::child::<Count>(&doc).map(|count| count.0), Some(0));
    let mut args = (false, 0);
    cx.emit_mut::<Edit>(&mut doc, &mut args);
    assert_eq!((args.1, Scope::child::<Count>(&doc).map(|count| count.0)), (2, Some(1)));

    // A destructor panics: the registry stays usable.
    Scope::child_mut::<Bomb>(&mut doc).expect("attached").0 = true;
    let message = panic_of(|| drop(doc)).err();
    assert_eq!(message.as_deref(), Some("the bomb"));
    let doc = cx.create(Doc { fail: false });
    assert_eq!(Scope::child_count(&doc), 2);
}

/// Which of the public types are `UnwindSafe` and `RefUnwindSafe`, as the compiler sees them.
/// A type that implements the trait makes the call ambiguous, so each line compiles only for a
/// type that does not.
#[test]
fn neither_a_context_nor_a_scope_nor_a_registry_is_unwind_safe() {
    /// `UnwindSafe`.
    struct Unwind;
    /// `RefUnwindSafe`.
    struct RefUnwind;
    trait Lacks<Trait, Marker> {
        fn lacks() {}
    }
    impl<T: ?Sized, Trait> Lacks<Trait, ()> for T {}
    impl<T: ?Sized + UnwindSafe> Lacks<Unwind, u8> for T {}
    impl<T: ?Sized + RefUnwindSafe> Lacks<RefUnwind, u8> for T {}

    <Cx<'static> as Lacks<Unwind, _>>::lacks();
    <Registry as Lacks<Unwind, _>>::lacks();
    <Registry as Lacks<RefUnwind, _>>::lacks();
    <Builder as Lacks<Unwind, _>>::lacks();
    <Scope<u8> as Lacks<Unwind, _>>::lacks();
    <Scope<u8> as Lacks<RefUnwind, _>>::lacks();
    <&Scope<u8> as Lacks<Unwind, _>>::lacks();
    <Children<'static> as Lacks<Unwind, _>>::lacks();
}

// ----------------------------------------------------------------- the duplicate report

struct Host;
struct Label(#[allow(dead_code)] &'static str);

fn duplicate(register: impl FnOnce(&mut Builder)) -> String {
    let mut builder = Builder::new();
    panic_of(move || register(&mut builder)).expect_err("a second child of the type")
}

/// The message of the case "another constructor, same place" lists four ways there. Each of
/// them arrives at that message.
#[test]
fn the_four_ways_to_one_place_with_two_constructors_get_the_message_that_lists_them() {
    const LISTS: &str = "by another constructor that reports the same place";
    const ENDS: &str = "so every mod attaches a type of its own";

    // "two `attach` calls report it (both in one `#[track_caller]` registration function"
    #[track_caller]
    fn two_calls(builder: &mut Builder) {
        builder.attach(|_, _: &mut Host| Label("first"));
        builder.attach(|_, _: &mut Host| Label("second"));
    }
    // "or both reached through one macro call)"
    macro_rules! two_in_a_macro {
        ($builder:expr) => {
            $builder.attach(|_, _: &mut Host| Label("first"));
            $builder.attach(|_, _: &mut Host| Label("second"));
        };
    }
    // "one `attach` call registers different constructors (it is passed them"
    fn passed<F: Fn(Cx<'_>, &mut Host) -> Label + Send + Sync + 'static>(builder: &mut Builder, constructor: F) {
        builder.attach(constructor);
    }
    // "or it is in a generic function that ran for different types)"
    fn generic<T: 'static>(builder: &mut Builder) {
        builder.attach(|_, _: &mut Host| Label(std::any::type_name::<T>()));
    }

    let messages = [
        duplicate(two_calls),
        duplicate(|builder| {
            two_in_a_macro!(builder);
        }),
        duplicate(|builder| {
            passed(builder, |_, _| Label("first"));
            passed(builder, |_, _| Label("second"));
        }),
        duplicate(|builder| {
            generic::<u8>(builder);
            generic::<u16>(builder);
        }),
    ];
    for message in &messages {
        assert!(message.contains(LISTS) && message.ends_with(ENDS), "{message}");
        assert!(message.contains("::Label` is already attached to `"), "{message}");
    }
}

/// `Builder::attach`, Panics: "Constructors that are passed as function pointers or as boxed
/// closures of one signature share a type, and so does one function that two mods pass, a
/// constructor that a crate exports for both: those are taken for the same constructor."
#[test]
fn one_function_that_two_mods_pass_is_told_to_run_once() {
    fn exported(_: Cx<'_>, _: &mut Host) -> Label {
        Label("exported")
    }
    let message = duplicate(|builder| {
        builder.attach(exported);
        builder.attach(exported);
    });
    assert!(message.contains("both with the same constructor") && message.ends_with("run it once"), "{message}");
}

// ----------------------------------------------------------------- the rest

/// `Event`: "A type that implements both `Event` and `EventMut` is two events under one name:
/// `emit` runs the hooks registered with `on`, `emit_mut` those registered with `on_mut`."
#[test]
fn a_type_that_is_both_kinds_is_two_events() {
    struct Both;
    impl Event for Both {
        type Parent = u8;
        type Args<'a> = Vec<&'static str>;
    }
    impl EventMut for Both {
        type Parent = u8;
        type Args<'a> = Vec<&'static str>;
    }
    let mut builder = Builder::new();
    builder.on::<Both>(|_, _, seen| seen.push("on"));
    builder.on_mut::<Both>(|_, _, seen| seen.push("on_mut"));
    let registry = builder.build();
    let cx = registry.cx();
    let mut scope = cx.create(1u8);
    let (mut shared, mut exclusive) = (Vec::new(), Vec::new());
    cx.emit::<Both>(&scope, &mut shared);
    cx.emit_mut::<Both>(&mut scope, &mut exclusive);
    assert_eq!((shared, exclusive), (vec!["on"], vec!["on_mut"]));
}

/// `Builder::attach`: "or it captures plain data and builds the `Rc` when it runs". The README:
/// "the closures a mod registers are `Send + Sync`: they cannot capture an `Rc`. Windows and
/// children can be anything."
#[test]
fn a_constructor_builds_the_rc_from_plain_data_and_children_are_anything() {
    struct Window(Rc<Cell<u32>>);
    struct Shared(Rc<Cell<u32>>);
    let start = 5u32;
    let mut builder = Builder::new();
    builder.attach(move |_, window: &mut Window| {
        window.0.set(window.0.get() + start);
        Shared(Rc::new(Cell::new(start)))
    });
    let registry = builder.build();
    let window = registry.cx().create(Window(Rc::new(Cell::new(1))));
    assert_eq!(window.0.get(), 6);
    assert_eq!(Scope::child::<Shared>(&window).map(|shared| shared.0.get()), Some(5));
}
