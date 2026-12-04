//! Join probes on attach-embedded-slot: the builder's own sketch (sketches::join), unmodified,
//! and a copy of it with one accessor added (evo::sketch_join).
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Hosted, Registry};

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

/// The builder's sketch, exactly as shipped.
fn visits(registry: &mut Registry, log: &Log, bomb: bool) {
    let visits = log.clone();
    sketches::join::join(
        registry,
        |room: &mut Hosted<Room>| room.0,
        |guest: &mut Hosted<Guest>| guest.0,
        move |room, guest| {
            if bomb && *room == "den" && *guest == "bomb" {
                panic!("the product constructor failed");
            }
            let label = format!("{room}/{guest}");
            visits.borrow_mut().push(format!("begin {label}"));
            Visit { label, log: visits.clone() }
        },
    );
}

fn products(room: &Hosted<Room>) -> Option<usize> {
    room.mods().get::<sketches::join::Membership<&str, Visit>>().map(sketches::join::Membership::products)
}

#[test]
fn j2_drop_order_of_the_older_parent() {
    let log = Log::default();
    let mut registry = Registry::new();
    let l = log.clone();
    registry.attach(move |_, _: &mut Hosted<Room>| Note("r1 (registered before the join)", l.clone()));
    visits(&mut registry, &log, false);
    let l = log.clone();
    registry.attach(move |_, _: &mut Hosted<Room>| (Note("r2 (registered after the join)", l.clone()), 0u8));

    let hall = registry.host(Room("hall"));
    let _ann = registry.host(Guest("ann"));
    take(&log);
    drop(hall);
    let order = take(&log);
    println!("J2 embedded-slot drop order of the older parent: {order:?}");
    assert_eq!(order, ["drop r2 (registered after the join)", "end hall/ann", "drop r1 (registered before the join)"]);
}

/// The builder's sketch: a product constructor panics while two rooms are alive.
#[test]
fn j3_zombie_after_a_failed_create_in_the_builders_sketch() {
    let log = Log::default();
    let mut registry = Registry::new();
    visits(&mut registry, &log, true);
    let hall = registry.host(Room("hall"));
    let den = registry.host(Room("den"));
    let failed = catch_unwind(AssertUnwindSafe(|| registry.host(Guest("bomb"))));
    assert!(failed.is_err());
    let after = take(&log);
    println!("J3 embedded-slot (builder's sketch): log={after:?} hall={:?} den={:?}", products(&hall), products(&den));
    // The guest "bomb" was never created, yet its visit to the hall is alive.
    assert_eq!(after, ["begin hall/bomb"]);
    assert_eq!(products(&hall), Some(1));
    drop(hall);
    assert_eq!(take(&log), ["end hall/bomb"], "the zombie lives until the surviving parent dies");
    drop(den);
}

/// A copy of the sketch with one accessor: what a long-lived parent accumulates.
#[test]
fn j4_garbage_in_a_long_lived_parent() {
    use evo::sketch_join::{Membership, join};
    let mut registry = Registry::new();
    join(&mut registry, |room: &mut Hosted<Room>| room.0, |guest: &mut Hosted<Guest>| guest.0, |_, _| 0u8);
    let hall = registry.host(Room("hall"));
    for _ in 0..10_000 {
        drop(registry.host(Guest("g")));
    }
    let membership = hall.mods().get::<Membership<&str, u8>>().unwrap();
    println!("J4 embedded-slot (builder's sketch): live products={} cells held={}", membership.products(), membership.cells());
    assert_eq!(membership.products(), 0);
    assert_eq!(membership.cells(), 10_000);
}

#[test]
fn j5_self_join() {
    let log = Log::default();
    let mut registry = Registry::new();
    let pairs = log.clone();
    sketches::join::join(
        &mut registry,
        |room: &mut Hosted<Room>| room.0,
        |room: &mut Hosted<Room>| room.0,
        move |a, b| {
            pairs.borrow_mut().push(format!("pair {a}+{b}"));
        },
    );
    let _x = registry.host(Room("x"));
    let _y = registry.host(Room("y"));
    let pairs = take(&log);
    println!("J5 embedded-slot self-join pairs: {pairs:?}");
}

/// No phase split: a join registered after one of its parents exists never pairs with it
/// (di 0.2 defect 10), and nothing reports it.
#[test]
fn j6_join_registered_after_an_instance_exists() {
    let log = Log::default();
    let mut registry = Registry::new();
    let hall = registry.host(Room("hall"));
    visits(&mut registry, &log, false);
    let _ann = registry.host(Guest("ann"));
    let seen = take(&log);
    println!("J6 embedded-slot: join registered after the hall exists, then a guest arrives: {seen:?} hall membership={:?}", products(&hall));
    assert!(seen.is_empty());
}

#[test]
fn j7_types_outside_the_join() {
    struct Other(u8);
    let log = Log::default();
    let mut registry = Registry::new();
    visits(&mut registry, &log, false);
    let other = registry.host(Other(1));
    assert!(other.mods().is_empty());
    assert_eq!(size_of::<Hosted<Other>>(), 24);
    let _ = other.0;
}
