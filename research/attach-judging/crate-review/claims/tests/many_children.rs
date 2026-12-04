//! "No recursion per child. Creating, emitting on, searching and dropping a scope are loops:
//! they take the same stack for ten thousand children as for one."
//!
//! The crate's own test shows that ten thousand children fit a 64 KiB stack. This one measures
//! the claim itself with a thousand children: every constructor, every hook of a shared and of
//! an exclusive event and every destructor records where the stack stands when it runs. In a
//! loop they all stand at the same place; with one frame per child the places would spread
//! over a thousand frames. The same on the two panic paths.

mod support;

use std::cell::RefCell;

use di::{Builder, Cx, Event, EventMut, Scope};
use support::panic_of;

const CHILDREN: usize = 1000;

thread_local! {
    static PLACES: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static PANIC_IN_CONSTRUCTOR: RefCell<Option<usize>> = const { RefCell::new(None) };
    static PANIC_IN_DROP: RefCell<Option<usize>> = const { RefCell::new(None) };
}

/// Records roughly where the stack pointer is.
#[inline(never)]
fn record() {
    let here = 0u8;
    let place = std::hint::black_box(&here) as *const u8 as usize;
    PLACES.with(|places| places.borrow_mut().push(place));
}

/// Takes what was recorded: how many, and how far apart the lowest and the highest are.
fn spread() -> (usize, usize) {
    let places = PLACES.with(|places| std::mem::take(&mut *places.borrow_mut()));
    let low = places.iter().min().copied().unwrap_or(0);
    let high = places.iter().max().copied().unwrap_or(0);
    (places.len(), high - low)
}

struct Crowd;

struct Kid<const K: usize>(Recorder);

/// Not generic: one destructor for all child types.
struct Recorder(usize);

impl Drop for Recorder {
    fn drop(&mut self) {
        record();
        if PANIC_IN_DROP.with(|at| *at.borrow()) == Some(self.0) {
            panic!("child {} panicked while it was dropped", self.0);
        }
    }
}

enum Look {}
impl Event for Look {
    type Parent = Crowd;
    type Args<'a> = usize;
}

enum Touch {}
impl EventMut for Touch {
    type Parent = Crowd;
    type Args<'a> = usize;
}

fn kid<const K: usize>(_: Cx<'_>, _: &mut Crowd) -> Kid<K> {
    record();
    if PANIC_IN_CONSTRUCTOR.with(|at| *at.borrow()) == Some(K) {
        panic!("constructor {K} panicked");
    }
    Kid(Recorder(K))
}

#[inline(never)]
fn attach_kid<const K: usize>(builder: &mut Builder) {
    builder
        .attach(kid::<K>)
        .on::<Look>(|_, _, kid, sum| {
            record();
            *sum += kid.0.0;
        })
        .on_mut::<Touch>(|_, _, kid, sum| {
            record();
            *sum += kid.0.0;
        });
}

fn attach_kids(builder: &mut Builder) {
    macro_rules! each_digit {
        ($next:ident $($digits:tt)*) => {
            $next!($($digits)* 0); $next!($($digits)* 1); $next!($($digits)* 2);
            $next!($($digits)* 3); $next!($($digits)* 4); $next!($($digits)* 5);
            $next!($($digits)* 6); $next!($($digits)* 7); $next!($($digits)* 8);
            $next!($($digits)* 9);
        };
    }
    macro_rules! tens {
        ($a:tt) => { each_digit!(ones $a); };
    }
    macro_rules! ones {
        ($a:tt $b:tt) => { each_digit!(one $a $b); };
    }
    macro_rules! one {
        ($a:tt $b:tt $c:tt) => {
            attach_kid::<{ $a * 100 + $b * 10 + $c }>(builder);
        };
    }
    each_digit!(tens);
}

/// What one frame per child would at least spread over: a thousand frames of 16 bytes.
const RECURSION: usize = CHILDREN * 16;
/// What a loop may spread over: the frames of the calls differ a little between the paths.
const LOOP: usize = 512;

#[test]
fn a_thousand_children_stand_at_one_place_of_the_stack() {
    let mut builder = Builder::new();
    attach_kids(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();
    let total: usize = (0..CHILDREN).sum();

    let mut scope = cx.create(Crowd);
    let (count, created) = spread();
    assert_eq!(count, CHILDREN);

    let mut sum = 0;
    cx.emit::<Look>(&scope, &mut sum);
    let (count, shared) = spread();
    assert_eq!((count, sum), (CHILDREN, total));

    let mut sum = 0;
    cx.emit_mut::<Touch>(&mut scope, &mut sum);
    let (count, exclusive) = spread();
    assert_eq!((count, sum), (CHILDREN, total));

    assert_eq!(Scope::child_count(&scope), CHILDREN);
    assert!(Scope::child::<Kid<999>>(&scope).is_some());
    assert!(Scope::child_mut::<Kid<999>>(&mut scope).is_some());
    let (_, children) = Scope::parts(&mut scope);
    assert_eq!(children.len(), CHILDREN);

    drop(scope);
    let (count, dropped) = spread();
    assert_eq!(count, CHILDREN);

    let scope = cx.create(Crowd);
    spread();
    let Crowd = Scope::into_parent(scope);
    let (count, taken) = spread();
    assert_eq!(count, CHILDREN);

    println!(
        "spread in bytes over {CHILDREN} children: create {created}, emit {shared}, \
         emit_mut {exclusive}, drop {dropped}, into_parent {taken}"
    );
    for (what, spread) in [
        ("create", created),
        ("emit", shared),
        ("emit_mut", exclusive),
        ("drop", dropped),
        ("into_parent", taken),
    ] {
        assert!(spread < LOOP, "{what} spreads over {spread} bytes");
        assert!(spread < RECURSION);
    }
}

#[test]
fn the_panic_paths_are_loops_too() {
    let mut builder = Builder::new();
    attach_kids(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();

    // The last constructor panics: 999 children are dropped by the unwind.
    PANIC_IN_CONSTRUCTOR.with(|at| *at.borrow_mut() = Some(CHILDREN - 1));
    let caught = panic_of(|| {
        // What the constructors recorded is not asked for here.
        let scope = cx.create(Crowd);
        drop(scope);
    });
    PANIC_IN_CONSTRUCTOR.with(|at| *at.borrow_mut() = None);
    assert_eq!(caught.expect("a panic").0, "constructor 999 panicked");
    let places = PLACES.with(|places| std::mem::take(&mut *places.borrow_mut()));
    assert_eq!(places.len(), CHILDREN + CHILDREN - 1);
    let drops = &places[CHILDREN..];
    let unwound = drops.iter().max().unwrap() - drops.iter().min().unwrap();

    // A child in the middle panics while it is dropped: the 500 older ones go while it unwinds.
    let scope = cx.create(Crowd);
    spread();
    PANIC_IN_DROP.with(|at| *at.borrow_mut() = Some(500));
    let caught = panic_of(move || drop(scope));
    PANIC_IN_DROP.with(|at| *at.borrow_mut() = None);
    assert_eq!(
        caught.expect("a panic").0,
        "child 500 panicked while it was dropped"
    );
    let places = PLACES.with(|places| std::mem::take(&mut *places.borrow_mut()));
    assert_eq!(places.len(), CHILDREN, "every child was dropped");
    let before = &places[..500];
    let after = &places[500..];
    let before = before.iter().max().unwrap() - before.iter().min().unwrap();
    let after = after.iter().max().unwrap() - after.iter().min().unwrap();

    println!(
        "spread in bytes: drops after a constructor panic {unwound}, drops before a destructor \
         panic {before}, drops after it {after}"
    );
    for (what, spread) in [
        ("unwinding a failed create", unwound),
        ("before the destructor panic", before),
        ("after the destructor panic", after),
    ] {
        assert!(spread < LOOP, "{what} spreads over {spread} bytes");
    }
}
