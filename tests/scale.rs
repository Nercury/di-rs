//! Ten thousand children on one parent: created, found, reached by a hook and dropped on a
//! small stack.
//!
//! A parent has one child per type, so this takes ten thousand child types and as many
//! instances of `Builder::attach`, each with what it instantiates in turn. Compiling them is
//! where the time goes: a first, unoptimized build of this file took about a minute where it
//! was written. The test itself runs in milliseconds.

use std::cell::Cell;

use di::{Builder, Cx, Event, Scope};

/// How many children the parent gets.
const CHILDREN: usize = 10_000;

/// The stack of the thread that registers, creates, emits and drops, in bytes. Code that took
/// one stack frame per child, as the drop glue of a linked list does, would not fit it.
const STACK: usize = 64 * 1024;

thread_local! {
    /// How many children were dropped on this thread.
    static DROPPED: Cell<usize> = const { Cell::new(0) };
}

/// The parent. Every constructor counts itself in.
struct Crowded {
    attached: usize,
}

/// One of ten thousand child types.
struct Kid<const K: usize>(Counted);

/// Knows its number and counts its drop. Not generic, so that the child types share one
/// destructor.
struct Counted(usize);

impl Drop for Counted {
    fn drop(&mut self) {
        DROPPED.with(|dropped| dropped.set(dropped.get() + 1));
    }
}

/// Emitted on a crowded parent. The child attached last has the only hook, which answers with
/// its number: the emit has to walk past every other child to lend it.
enum WhoIsLast {}

impl Event for WhoIsLast {
    type Parent = Crowded;
    type Args<'a> = usize;
}

fn kid<const K: usize>(_: Cx<'_>, crowded: &mut Crowded) -> Kid<K> {
    crowded.attached += 1;
    Kid(Counted(K))
}

/// Attaches child type `K`, unless it is the last one.
// Out of line: `attach_kids` calls this ten thousand times.
#[inline(never)]
fn attach_kid<const K: usize>(builder: &mut Builder) {
    if K + 1 < CHILDREN {
        builder.attach(kid::<K>);
    }
}

/// Attaches child type `K` with the hook of [`WhoIsLast`].
fn attach_last<const K: usize>(builder: &mut Builder) {
    builder
        .attach(kid::<K>)
        .on::<WhoIsLast>(|_, _, kid, last| *last = kid.0.0);
}

/// Attaches the child types 0 to 9999 to `Crowded`, in that order, the last one with the hook.
fn attach_kids(builder: &mut Builder) {
    // One call per number from 0000 to 9999, a digit per macro level.
    macro_rules! each_digit {
        ($next:ident $($digits:tt)*) => {
            $next!($($digits)* 0); $next!($($digits)* 1); $next!($($digits)* 2);
            $next!($($digits)* 3); $next!($($digits)* 4); $next!($($digits)* 5);
            $next!($($digits)* 6); $next!($($digits)* 7); $next!($($digits)* 8);
            $next!($($digits)* 9);
        };
    }
    macro_rules! hundreds {
        ($a:tt) => { each_digit!(tens $a); };
    }
    macro_rules! tens {
        ($a:tt $b:tt) => { each_digit!(ones $a $b); };
    }
    macro_rules! ones {
        ($a:tt $b:tt $c:tt) => { each_digit!(one $a $b $c); };
    }
    macro_rules! one {
        ($a:tt $b:tt $c:tt $d:tt) => {
            attach_kid::<{ $a * 1000 + $b * 100 + $c * 10 + $d }>(builder);
        };
    }
    each_digit!(hundreds);
    attach_last::<{ CHILDREN - 1 }>(builder);
}

fn ten_thousand_children() {
    let mut builder = Builder::new();
    attach_kids(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();

    let mut scope = cx.create(Crowded { attached: 0 });
    assert_eq!(scope.attached, CHILDREN, "every constructor ran");
    assert_eq!(Scope::child_count(&scope), CHILDREN);

    // Found by type: the first child, one in the middle and the last, which is the longest walk.
    let numbers = (
        Scope::child::<Kid<0>>(&scope).map(|kid| kid.0.0),
        Scope::child::<Kid<5000>>(&scope).map(|kid| kid.0.0),
        Scope::child_mut::<Kid<9999>>(&mut scope).map(|kid| kid.0.0),
    );
    assert_eq!(numbers, (Some(0), Some(5000), Some(9999)));

    let mut last = usize::MAX;
    cx.emit::<WhoIsLast>(&scope, &mut last);
    assert_eq!(last, CHILDREN - 1, "the hook got the child attached last");

    drop(scope);
    assert_eq!(DROPPED.get(), CHILDREN, "every child was dropped");

    // Taking the parent out drops the children the same way.
    let parent = Scope::into_parent(cx.create(Crowded { attached: 0 }));
    assert_eq!((parent.attached, DROPPED.get()), (CHILDREN, 2 * CHILDREN));
}

#[test]
fn ten_thousand_children_are_created_used_and_dropped_on_a_small_stack() {
    let thread = std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(ten_thousand_children)
        .expect("the thread starts");
    thread.join().expect("the scope fits the stack");
}
