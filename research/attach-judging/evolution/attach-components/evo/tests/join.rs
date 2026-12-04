//! Join probes on unmodified attach-components.
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Registry, Scope};
use evo::join::{Membership, SideA, SideB, join};

type Log = Rc<RefCell<Vec<String>>>;
fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

struct Room(&'static str, u32);
struct Guest(&'static str);

struct Visit {
    label: String,
    pings: u32,
    log: Log,
}
impl Drop for Visit {
    fn drop(&mut self) {
        self.log.borrow_mut().push(format!("end {} after {} pings", self.label, self.pings));
    }
}

struct Note(&'static str, Log);
impl Drop for Note {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("drop {}", self.0));
    }
}
struct Note2(Note);

/// An event either parent's crate may emit on its scope.
struct Ping;

struct Visits; // the key of this join
type RoomSide = Membership<&'static str, Visit, Visits, SideA>;
type GuestSide = Membership<&'static str, Visit, Visits, SideB>;

fn visits(registry: &mut Registry, log: &Log, bomb: bool) {
    let visits = log.clone();
    join::<Visits, _, _, _, _, _>(
        registry,
        |room: &mut Room| room.0,
        |guest: &mut Guest| guest.0,
        move |_, room, guest| {
            if bomb && *room == "den" && *guest == "bomb" {
                panic!("the product constructor failed");
            }
            let label = format!("{room}/{guest}");
            visits.borrow_mut().push(format!("begin {label}"));
            Visit { label, pings: 0, log: visits.clone() }
        },
        // The product takes part in the behaviour of BOTH parents: each hook gets `&mut` to its
        // parent and reaches the products through the membership.
        |room_side| {
            room_side.on(|room: &mut Room, membership: &mut RoomSide, _: &mut Ping| {
                membership.each(|visit| {
                    visit.pings += 1;
                    room.1 += 1; // the product patches the OLDER parent too, at use time
                });
            });
        },
        |guest_side| {
            guest_side.on(|_: &mut Guest, membership: &mut GuestSide, _: &mut Ping| membership.each(|visit| visit.pings += 10));
        },
    );
}

fn products(room: &Scope<Room>) -> Option<usize> {
    room.get::<RoomSide>().map(Membership::live_products)
}

#[test]
fn j1_lifecycle_and_behaviour_through_both_parents() {
    let log = Log::default();
    let mut registry = Registry::new();
    visits(&mut registry, &log, false);

    let mut hall = registry.create(Room("hall", 0));
    assert!(take(&log).is_empty());
    let mut ann = registry.create(Guest("ann"));
    let bob = registry.create(Guest("bob"));
    assert_eq!(take(&log), ["begin hall/ann", "begin hall/bob"]);
    assert_eq!(products(&hall), Some(2));

    hall.emit(&mut Ping); // both visits +1, room counter +2
    ann.emit(&mut Ping); // ann's visit +10
    assert_eq!(hall.1, 2);

    drop(ann);
    assert_eq!(take(&log), ["end hall/ann after 11 pings"]);
    let den = registry.create(Room("den", 0));
    assert_eq!(take(&log), ["begin den/bob"]);
    drop(hall);
    assert_eq!(take(&log), ["end hall/bob after 1 pings"]);
    drop(bob);
    assert_eq!(take(&log), ["end den/bob after 0 pings"]);
    drop(den);
    assert!(take(&log).is_empty());
}

#[test]
fn j2_drop_order_of_the_older_parent() {
    let log = Log::default();
    let mut registry = Registry::new();
    let l = log.clone();
    registry.attach(move |_, _: &mut Room| Note("r1 (registered before the join)", l.clone()));
    visits(&mut registry, &log, false);
    let l = log.clone();
    registry.attach(move |_, _: &mut Room| Note2(Note("r2 (registered after the join)", l.clone())));

    let hall = registry.create(Room("hall", 0));
    let _ann = registry.create(Guest("ann"));
    take(&log);
    drop(hall);
    let order = take(&log);
    println!("J2 components drop order of the older parent: {order:?}");
    assert_eq!(order, ["drop r2 (registered after the join)", "end hall/ann after 0 pings", "drop r1 (registered before the join)"]);
}

#[test]
fn j3_panic_in_a_product_constructor() {
    let log = Log::default();
    let mut registry = Registry::new();
    visits(&mut registry, &log, true);
    let hall = registry.create(Room("hall", 0));
    let den = registry.create(Room("den", 0));
    let failed = catch_unwind(AssertUnwindSafe(|| registry.create(Guest("bomb"))));
    assert!(failed.is_err());
    let after = take(&log);
    println!("J3 components: log={after:?} hall={:?} den={:?}", products(&hall), products(&den));
    assert_eq!(after, ["begin hall/bomb", "end hall/bomb after 0 pings"]);
    let carl = registry.create(Guest("carl"));
    assert_eq!(products(&hall), Some(1));
    drop(carl);
}

#[test]
fn j4_garbage_in_a_long_lived_parent() {
    let log = Log::default();
    let mut registry = Registry::new();
    visits(&mut registry, &log, false);
    let hall = registry.create(Room("hall", 0));
    for _ in 0..10_000 {
        drop(registry.create(Guest("g")));
    }
    let membership = hall.get::<RoomSide>().unwrap();
    println!("J4 components: live products={} cells held={}", membership.live_products(), membership.cells());
    assert_eq!(membership.cells(), 10_000);
}

#[test]
fn j5_self_join() {
    struct Pairs;
    let log = Log::default();
    let mut registry = Registry::new();
    let pairs = log.clone();
    join::<Pairs, _, _, _, _, _>(
        &mut registry,
        |room: &mut Room| room.0,
        |room: &mut Room| room.0,
        move |_, a, b| {
            pairs.borrow_mut().push(format!("pair {a}+{b}"));
        },
        |_| {},
        |_| {},
    );
    let _x = registry.create(Room("x", 0));
    let _y = registry.create(Room("y", 0));
    let pairs = take(&log);
    println!("J5 components self-join pairs: {pairs:?}");
}

/// The live-instance index is state captured by the registered closures. A registration made
/// while a joined parent is alive is rejected by this design for that type.
#[test]
fn j6_registering_a_second_join_while_instances_live() {
    struct Second;
    let log = Log::default();
    let mut registry = Registry::new();
    visits(&mut registry, &log, false);
    let hall = registry.create(Room("hall", 0));
    let result = catch_unwind(AssertUnwindSafe(|| {
        join::<Second, _, _, _, _, _>(
            &mut registry,
            |room: &mut Room| room.0,
            |guest: &mut Guest| guest.0,
            |_, _, _| (),
            |_| {},
            |_| {},
        );
    }));
    println!("J6 components: registering a join for Room while a Room scope is alive -> {}", if result.is_err() { "panic (rejected)" } else { "accepted" });
    drop(hall);
}

#[test]
fn j7_types_outside_the_join() {
    struct Other(u8);
    let log = Log::default();
    let mut registry = Registry::new();
    visits(&mut registry, &log, false);
    let other = registry.create(Other(1));
    assert_eq!(other.component_count(), 0);
    assert_eq!(size_of::<Scope<Other>>(), 40);
    let _ = other.0;
}
