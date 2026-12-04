//! Several parents, route 1 (two ordinary mods + a weak index), on the UNCHANGED di of
//! research/attach. J1 to J7 repeat the probes that ran on the four candidates; J8 to J10 are new
//! and ask what hooks kept in the registry change for a join.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Builder, Event, EventMut, Scope};
use evo_base::join::{Membership, join};

type Log = Rc<RefCell<Vec<String>>>;
fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

struct Room(&'static str);
struct Guest {
    name: &'static str,
    spoke: u32,
}
fn guest(name: &'static str) -> Guest {
    Guest { name, spoke: 0 }
}

struct Visit {
    label: String,
    words: u32,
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

/// Shared event of `Room`: who is visiting?
enum RollCall {}
impl Event for RollCall {
    type Parent = Room;
    type Args<'a> = &'a mut Vec<String>;
}

/// Exclusive event of `Guest`: the guest says a word; every visit it takes part in hears it.
enum Speak {}
impl EventMut for Speak {
    type Parent = Guest;
    type Args<'a> = ();
}

type RoomSide = Membership<&'static str, Visit>;

/// The join of rooms and guests, with the product taking part in the behaviour of both parents.
fn visits(builder: &mut Builder, log: &Log) {
    let visits = log.clone();
    join(
        builder,
        |room: &mut Room| room.0,
        |guest: &mut Guest| guest.name,
        move |_, room, guest| {
            let label = format!("{room}/{guest}");
            visits.borrow_mut().push(format!("begin {label}"));
            Visit { label, words: 0, log: visits.clone() }
        },
        |room_side| {
            room_side.on::<RollCall>(|_, _, membership, present| {
                membership.each(|visit| present.push(format!("{} ({} words)", visit.label, visit.words)));
            });
        },
        |guest_side| {
            guest_side.on_mut::<Speak>(|_, guest, membership, ()| {
                guest.spoke += 1;
                membership.each_mut(|visit| visit.words += 1);
            });
        },
    );
}

fn products(room: &Scope<Room>) -> Option<usize> {
    room.child::<RoomSide>().map(Membership::live_products)
}

#[test]
fn j1_lifecycle() {
    let log = Log::default();
    let mut builder = Builder::new();
    visits(&mut builder, &log);
    let registry = builder.build();
    let cx = registry.cx();

    let hall = cx.create(Room("hall"));
    assert!(take(&log).is_empty());
    let ann = cx.create(guest("ann"));
    let bob = cx.create(guest("bob"));
    assert_eq!(take(&log), ["begin hall/ann", "begin hall/bob"]);
    assert_eq!(products(&hall), Some(2));
    drop(ann);
    assert_eq!(take(&log), ["end hall/ann"]);
    let den = cx.create(Room("den"));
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
    visits(&mut builder, &log);
    let l = log.clone();
    builder.attach(move |_, _: &mut Room| Box::new(Note("r2 (registered after the join)", l.clone())));
    let registry = builder.build();
    let cx = registry.cx();

    let hall = cx.create(Room("hall")); // builds r1, membership, r2
    let _ann = cx.create(guest("ann")); // builds the visit: the newest thing hall takes part in
    take(&log);
    drop(hall);
    let order = take(&log);
    println!("J2 attach: drop order of the older parent: {order:?}");
    // Construction order: r1, [membership], r2, visit. Reverse order would end the visit first.
    assert_eq!(order, ["drop r2 (registered after the join)", "end hall/ann", "drop r1 (registered before the join)"]);
}

#[test]
fn j3_panic_in_a_product_constructor() {
    let log = Log::default();
    let mut builder = Builder::new();
    let visits = log.clone();
    join(
        &mut builder,
        |room: &mut Room| room.0,
        |guest: &mut Guest| guest.name,
        move |_, room, guest| {
            if *room == "den" && *guest == "bomb" {
                panic!("the product constructor failed");
            }
            let label = format!("{room}/{guest}");
            visits.borrow_mut().push(format!("begin {label}"));
            Visit { label, words: 0, log: visits.clone() }
        },
        |_| {},
        |_| {},
    );
    let registry = builder.build();
    let cx = registry.cx();
    let hall = cx.create(Room("hall"));
    let den = cx.create(Room("den"));
    let failed = catch_unwind(AssertUnwindSafe(|| cx.create(guest("bomb"))));
    assert!(failed.is_err());
    let after = take(&log);
    println!("J3 attach: log={after:?} hall={:?} den={:?}", products(&hall), products(&den));
    assert_eq!(after, ["begin hall/bomb", "end hall/bomb"], "no zombie: the visit made before the failure is ended");
    assert_eq!((products(&hall), products(&den)), (Some(0), Some(0)));
    // The registry is still usable.
    let carl = cx.create(guest("carl"));
    assert_eq!(products(&hall), Some(1));
    drop(carl);
}

/// A long-lived parent with many short-lived partners: what accumulates?
#[test]
fn j4_garbage_in_a_long_lived_parent() {
    let log = Log::default();
    let mut builder = Builder::new();
    visits(&mut builder, &log);
    let registry = builder.build();
    let cx = registry.cx();
    let hall = cx.create(Room("hall"));
    for _ in 0..10_000 {
        drop(cx.create(guest("g")));
    }
    let membership = hall.child::<RoomSide>().unwrap();
    println!("J4 attach: live products={} cells held={}", membership.live_products(), membership.cells());
    assert_eq!(membership.live_products(), 0);
    assert_eq!(membership.cells(), 10_000);
}

/// A type joined with itself. On attach-lean-erased this paired four ways. Here both sides attach
/// a `Membership<&str, ()>` to `Room`, and the one-child-per-type rule rejects the second.
#[test]
fn j5_self_join() {
    let mut builder = Builder::new();
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        join(&mut builder, |room: &mut Room| room.0, |room: &mut Room| room.0, |_, _, _| (), |_| {}, |_| {});
    }));
    let message = outcome.err().and_then(|panic| panic.downcast_ref::<String>().cloned()).unwrap_or_default();
    println!("J5 attach: self-join -> {message}");
    assert!(message.contains("is already attached to `join::Room`"), "{message}");
}

/// A product constructor that creates another partner through its Cx (re-entrancy).
#[test]
fn j6_reentrant_create_in_a_product_constructor() {
    let log = Log::default();
    let mut builder = Builder::new();
    let visits = log.clone();
    let extra: Rc<RefCell<Vec<Scope<Room>>>> = Rc::default();
    let keep = extra.clone();
    join(
        &mut builder,
        |room: &mut Room| room.0,
        |guest: &mut Guest| guest.name,
        move |cx, room, guest| {
            let label = format!("{room}/{guest}");
            visits.borrow_mut().push(format!("begin {label}"));
            if *room == "hall" && *guest == "ann" {
                // While ann is being built, her visit to the hall opens another room.
                keep.borrow_mut().push(cx.create(Room("annex")));
            }
            Visit { label, words: 0, log: visits.clone() }
        },
        |_| {},
        |_| {},
    );
    let registry = builder.build();
    let cx = registry.cx();
    let _hall = cx.create(Room("hall"));
    let _ann = cx.create(guest("ann"));
    let seen = take(&log);
    println!("J6 attach: {seen:?}");
    assert!(seen.iter().any(|line| line == "begin annex/ann"), "the annex is paired with ann: {seen:?}");
    extra.borrow_mut().clear();
}

/// Cost for a parent type that takes part in no join, with the join registered.
#[test]
fn j7_types_outside_the_join() {
    struct Other(u8);
    let log = Log::default();
    let mut builder = Builder::new();
    visits(&mut builder, &log);
    let registry = builder.build();
    let other = registry.cx().create(Other(1));
    assert_eq!(other.child_count(), 0);
    assert_eq!(size_of::<Scope<Other>>(), 24);
    let _ = other.0;
}

/// J8 (new). The product takes part in the behaviour of BOTH parents: a guest's exclusive event
/// changes the visit, a room's shared event shows it. It works, through the membership's hooks.
#[test]
fn j8_the_product_takes_part_in_the_behaviour_of_both_parents() {
    let log = Log::default();
    let mut builder = Builder::new();
    visits(&mut builder, &log);
    let registry = builder.build();
    let cx = registry.cx();

    let hall = cx.create(Room("hall"));
    let mut ann = cx.create(guest("ann"));
    let bob = cx.create(guest("bob"));
    ann.emit_mut::<Speak>(cx, &mut ());
    ann.emit_mut::<Speak>(cx, &mut ());
    let mut present = Vec::new();
    hall.emit::<RollCall>(cx, &mut &mut present);
    println!("J8 attach: {present:?}");
    assert_eq!(present, ["hall/ann (2 words)", "hall/bob (0 words)"]);
    assert_eq!(ann.spoke, 2);

    // After a partner died, its product no longer takes part: no hook is left behind.
    drop(ann);
    present.clear();
    hall.emit::<RollCall>(cx, &mut &mut present);
    assert_eq!(present, ["hall/bob (0 words)"]);
    drop(bob);

    // What the product is: a shared cell with a run-time borrow. The mod itself is no longer a
    // plain struct lent by one owner; `Rc`, `RefCell` and `Weak` are back, inside the join helper.
    let helper = include_str!("../src/join.rs");
    let count = |word: &str| helper.matches(word).count();
    println!(
        "J8 attach: in the join helper: Rc x{} RefCell x{} Weak x{}",
        count("Rc<"),
        count("RefCell<"),
        count("Weak<")
    );
}

/// J9 (new). A hook that reaches the products runs user code while the join's own lists are in
/// use. A room's hook that creates a guest adds a product to the list it is walking.
#[test]
fn j9_a_product_hook_that_creates_a_partner() {
    enum Invite {}
    impl Event for Invite {
        type Parent = Room;
        type Args<'a> = &'a mut Vec<Scope<Guest>>;
    }

    for careful in [true, false] {
        let log = Log::default();
        let mut builder = Builder::new();
        let visits = log.clone();
        join(
            &mut builder,
            |room: &mut Room| room.0,
            |guest: &mut Guest| guest.name,
            move |_, room, guest| {
                let label = format!("{room}/{guest}");
                visits.borrow_mut().push(format!("begin {label}"));
                Visit { label, words: 0, log: visits.clone() }
            },
            move |room_side| {
                room_side.on::<Invite>(move |cx, _, membership, invited| {
                    // Every guest that is here brings a friend.
                    let mut bring = |visit: &Visit| {
                        if !visit.label.ends_with("friend") {
                            invited.push(cx.create(guest("friend")));
                        }
                    };
                    if careful {
                        membership.each(&mut bring)
                    } else {
                        membership.each_keeping_the_list_borrowed(&mut bring)
                    }
                });
            },
            |_| {},
        );
        let registry = builder.build();
        let cx = registry.cx();
        let hall = cx.create(Room("hall"));
        let _ann = cx.create(guest("ann"));
        take(&log);
        let mut invited = Vec::new();
        let outcome = catch_unwind(AssertUnwindSafe(|| hall.emit::<Invite>(cx, &mut &mut invited)));
        let message = outcome.err().map(|panic| {
            panic
                .downcast_ref::<String>()
                .cloned()
                .or(panic.downcast_ref::<&str>().map(|text| text.to_string()))
                .unwrap_or_default()
        });
        println!("J9 attach: careful={careful}: {:?}, log {:?}", message, take(&log));
        if careful {
            assert!(message.is_none());
            assert_eq!(products(&hall), Some(2));
        } else {
            assert!(message.is_some_and(|message| message.contains("already borrowed")));
        }
    }
}

/// J10 (new). Hooks of the join run at the position of the membership among the parent's hooks,
/// which is where the join was registered, whenever the products were made.
#[test]
fn j10_product_hooks_run_at_the_position_of_the_join() {
    let log = Log::default();
    let mut builder = Builder::new();
    builder.on::<RollCall>(|_, _, present| present.push("before the join".to_string()));
    visits(&mut builder, &log);
    builder.on::<RollCall>(|_, _, present| present.push("after the join".to_string()));
    let registry = builder.build();
    let cx = registry.cx();
    let hall = cx.create(Room("hall"));
    let _ann = cx.create(guest("ann"));
    let mut present = Vec::new();
    hall.emit::<RollCall>(cx, &mut &mut present);
    assert_eq!(present, ["before the join", "hall/ann (0 words)", "after the join"]);
}
