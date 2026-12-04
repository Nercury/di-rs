//! Join probes on unmodified attach-lean-erased.
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Builder, Scope};
use evo::join::{Membership, join};

type Log = Rc<RefCell<Vec<String>>>;
fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

struct Room(&'static str);
struct Guest(&'static str);

struct Visit {
    label: String,
    log: Log,
}
impl Drop for Visit {
    fn drop(&mut self) {
        self.log.borrow_mut().push(format!("end {}", self.label));
    }
}

struct Note(&'static str, Log);
impl Drop for Note {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("drop {}", self.0));
    }
}

fn visits(builder: &mut Builder, log: &Log, guard_first: bool) {
    let visits = log.clone();
    join(
        builder,
        guard_first,
        |room: &mut Room| room.0,
        |guest: &mut Guest| guest.0,
        move |_, room, guest| {
            let label = format!("{room}/{guest}");
            visits.borrow_mut().push(format!("begin {label}"));
            Visit { label, log: visits.clone() }
        },
    );
}

fn products(room: &Scope<Room>) -> Option<usize> {
    room.child::<Membership<&str, Visit>>().map(Membership::live_products)
}

#[test]
fn j1_lifecycle() {
    let log = Log::default();
    let mut builder = Builder::new();
    visits(&mut builder, &log, true);
    let registry = builder.build();

    let hall = registry.create(Room("hall"));
    assert!(take(&log).is_empty());
    let ann = registry.create(Guest("ann"));
    let bob = registry.create(Guest("bob"));
    assert_eq!(take(&log), ["begin hall/ann", "begin hall/bob"]);
    assert_eq!(products(&hall), Some(2));
    drop(ann);
    assert_eq!(take(&log), ["end hall/ann"]);
    let den = registry.create(Room("den"));
    assert_eq!(take(&log), ["begin den/bob"]);
    drop(hall);
    assert_eq!(take(&log), ["end hall/bob"]);
    drop(bob);
    assert_eq!(take(&log), ["end den/bob"]);
    drop(den);
    assert!(take(&log).is_empty());
}

/// Where does a product die relative to the older parent's other children?
#[test]
fn j2_drop_order_of_the_older_parent() {
    let log = Log::default();
    let mut builder = Builder::new();
    let l = log.clone();
    builder.attach(move |_, _: &mut Room| Note("r1 (registered before the join)", l.clone()));
    visits(&mut builder, &log, true);
    let l = log.clone();
    builder.attach(move |_, _: &mut Room| Note("r2 (registered after the join)", l.clone()));
    let registry = builder.build();

    let hall = registry.create(Room("hall")); // builds r1, membership, r2
    let _ann = registry.create(Guest("ann")); // builds the visit: the newest thing hall takes part in
    take(&log);
    drop(hall);
    let order = take(&log);
    println!("J2 lean-erased drop order of the older parent: {order:?}");
    // construction order: r1, [membership], r2, visit. Reverse would end the visit first.
    assert_eq!(order, ["drop r2 (registered after the join)", "end hall/ann", "drop r1 (registered before the join)"]);
}

/// A product constructor that panics while two partners are alive.
fn panic_case(guard_first: bool) -> (Vec<String>, Option<usize>, Option<usize>) {
    let log = Log::default();
    let mut builder = Builder::new();
    let visits = log.clone();
    join(
        &mut builder,
        guard_first,
        |room: &mut Room| room.0,
        |guest: &mut Guest| guest.0,
        move |_, room, guest| {
            if *room == "den" && *guest == "bomb" {
                panic!("the product constructor failed");
            }
            let label = format!("{room}/{guest}");
            visits.borrow_mut().push(format!("begin {label}"));
            Visit { label, log: visits.clone() }
        },
    );
    let registry = builder.build();
    let hall = registry.create(Room("hall"));
    let den = registry.create(Room("den"));
    let failed = catch_unwind(AssertUnwindSafe(|| registry.create(Guest("bomb"))));
    assert!(failed.is_err());
    let after = take(&log);
    let result = (after, products(&hall), products(&den));
    // the registry is still usable
    let carl = registry.create(Guest("carl"));
    assert_eq!(products(&hall).unwrap(), result.1.unwrap() + 1);
    drop(carl);
    result
}

#[test]
fn j3_panic_in_a_product_constructor() {
    let (log, hall, den) = panic_case(true);
    println!("J3 lean-erased guard first: log={log:?} hall={hall:?} den={den:?}");
    assert_eq!(log, ["begin hall/bomb", "end hall/bomb"]);
    assert_eq!((hall, den), (Some(0), Some(0)));

    let (log, hall, den) = panic_case(false);
    println!("J3 lean-erased sketch order (guard last): log={log:?} hall={hall:?} den={den:?}");
    // The zombie: the guest was never created, its visit to the hall lives on.
    assert_eq!(log, ["begin hall/bomb"]);
    assert_eq!((hall, den), (Some(1), Some(0)));
}

/// A long-lived parent with many short-lived partners: what accumulates?
#[test]
fn j4_garbage_in_a_long_lived_parent() {
    let log = Log::default();
    let mut builder = Builder::new();
    visits(&mut builder, &log, true);
    let registry = builder.build();
    let hall = registry.create(Room("hall"));
    for _ in 0..10_000 {
        drop(registry.create(Guest("g")));
    }
    let membership = hall.child::<Membership<&str, Visit>>().unwrap();
    println!("J4 lean-erased: live products={} cells held={}", membership.live_products(), membership.cells());
    assert_eq!(membership.live_products(), 0);
    assert_eq!(membership.cells(), 10_000);
}

/// A type joined with itself.
#[test]
fn j5_self_join() {
    let log = Log::default();
    let mut builder = Builder::new();
    let pairs = log.clone();
    join(
        &mut builder,
        true,
        |room: &mut Room| room.0,
        |room: &mut Room| room.0,
        move |_, a, b| {
            pairs.borrow_mut().push(format!("pair {a}+{b}"));
        },
    );
    let registry = builder.build();
    let _x = registry.create(Room("x"));
    let _y = registry.create(Room("y"));
    let pairs = take(&log);
    println!("J5 lean-erased self-join pairs: {pairs:?}");
}

/// A product constructor that creates another partner through its Cx (re-entrancy).
#[test]
fn j6_reentrant_create_in_a_product_constructor() {
    for guard_first in [true, false] {
        let log = Log::default();
        let mut builder = Builder::new();
        let visits = log.clone();
        let extra: Rc<RefCell<Vec<Scope<Room>>>> = Rc::default();
        let keep = extra.clone();
        join(
            &mut builder,
            guard_first,
            |room: &mut Room| room.0,
            |guest: &mut Guest| guest.0,
            move |cx, room, guest| {
                let label = format!("{room}/{guest}");
                visits.borrow_mut().push(format!("begin {label}"));
                if *room == "hall" && *guest == "ann" {
                    // while ann is being built, her visit to the hall opens another room
                    keep.borrow_mut().push(cx.create(Room("annex")));
                }
                Visit { label, log: visits.clone() }
            },
        );
        let registry = builder.build();
        let _hall = registry.create(Room("hall"));
        let _ann = registry.create(Guest("ann"));
        let seen = take(&log);
        println!("J6 lean-erased guard_first={guard_first}: {seen:?}");
        let has_annex_pair = seen.iter().any(|line| line == "begin annex/ann");
        assert_eq!(has_annex_pair, guard_first, "the annex is paired with ann only if ann is indexed before her products are made");
        extra.borrow_mut().clear();
    }
}

/// Cost for a parent type that takes part in no join, with the join registered.
#[test]
fn j7_types_outside_the_join() {
    struct Other(u8);
    let log = Log::default();
    let mut builder = Builder::new();
    visits(&mut builder, &log, true);
    let registry = builder.build();
    let other = registry.create(Other(1));
    assert_eq!(other.child_count(), 0);
    assert_eq!(size_of::<Scope<Other>>(), 24);
    let _ = other.0;
}
