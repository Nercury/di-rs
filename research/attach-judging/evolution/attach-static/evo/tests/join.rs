//! Join probes on unmodified attach-static: two independently owned parents.
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Create, Registry};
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

fn visit(log: &Log, bomb: bool) -> impl Fn(&&'static str, &&'static str) -> Visit {
    let visits = log.clone();
    move |room, guest| {
        if bomb && *room == "den" && *guest == "bomb" {
            panic!("the product constructor failed");
        }
        let label = format!("{room}/{guest}");
        visits.borrow_mut().push(format!("begin {label}"));
        Visit { label, log: visits.clone() }
    }
}

#[test]
fn j1_lifecycle() {
    let log = Log::default();
    let registry = Registry::new()
        .with(di::parent::<Room>())
        .with(di::parent::<Guest>())
        .with(join(|room: &mut Room| room.0, |guest: &mut Guest| guest.0, visit(&log, false)));

    let hall = registry.create(Room("hall"));
    assert!(take(&log).is_empty());
    let ann = registry.create(Guest("ann"));
    let bob = registry.create(Guest("bob"));
    assert_eq!(take(&log), ["begin hall/ann", "begin hall/bob"]);
    assert_eq!(hall.child::<Membership<&str, Visit>, _>().live_products(), 2);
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

    // What the composition looks like and what it does to the auto traits.
    println!("J1 static registry type: {}", std::any::type_name_of_val(&registry));
    println!("J1 static registry size: {} bytes", size_of_val(&registry));
}

#[test]
fn j2_drop_order_of_the_older_parent() {
    let log = Log::default();
    let (l1, l2) = (log.clone(), log.clone());
    let registry = Registry::new()
        .with(di::parent::<Room>())
        .with(di::parent::<Guest>())
        .with(di::attach::<Room, _>(di::mod_fn(move |_: &mut Room| Note("r1 (registered before the join)", l1.clone()))))
        .with(join(|room: &mut Room| room.0, |guest: &mut Guest| guest.0, visit(&log, false)))
        .with(di::attach::<Room, _>(di::mod_fn(move |_: &mut Room| Note("r2 (registered after the join)", l2.clone()))));

    let hall = registry.create(Room("hall"));
    let _ann = registry.create(Guest("ann"));
    take(&log);
    drop(hall);
    let order = take(&log);
    println!("J2 static drop order of the older parent: {order:?}");
    assert_eq!(order, ["drop r2 (registered after the join)", "end hall/ann", "drop r1 (registered before the join)"]);
}

#[test]
fn j3_panic_in_a_product_constructor() {
    let log = Log::default();
    let registry = Registry::new()
        .with(di::parent::<Room>())
        .with(di::parent::<Guest>())
        .with(join(|room: &mut Room| room.0, |guest: &mut Guest| guest.0, visit(&log, true)));
    let hall = registry.create(Room("hall"));
    let den = registry.create(Room("den"));
    let failed = catch_unwind(AssertUnwindSafe(|| registry.create(Guest("bomb"))));
    assert!(failed.is_err());
    let after = take(&log);
    let count = |room: &di::Scope<Room, _>| -> usize {
        let membership: &Membership<&str, Visit> = room.child();
        membership.live_products()
    };
    println!("J3 static: log={after:?} hall={} den={}", count(&hall), count(&den));
    assert_eq!(after, ["begin hall/bomb", "end hall/bomb"]);
}

#[test]
fn j5_self_join() {
    let log = Log::default();
    let pairs = log.clone();
    let registry = Registry::new().with(di::parent::<Room>()).with(join(
        |room: &mut Room| room.0,
        |room: &mut Room| room.0,
        move |a: &&str, b: &&str| {
            pairs.borrow_mut().push(format!("pair {a}+{b}"));
        },
    ));
    let _x = registry.create(Room("x"));
    let _y = registry.create(Room("y"));
    let pairs = take(&log);
    println!("J5 static self-join pairs: {pairs:?}");
}

#[test]
fn j7_types_outside_the_join() {
    struct Other(#[allow(dead_code)] u8);
    let log = Log::default();
    let registry = Registry::new()
        .with(di::parent::<Room>())
        .with(di::parent::<Guest>())
        .with(di::parent::<Other>())
        .with(join(|room: &mut Room| room.0, |guest: &mut Guest| guest.0, visit(&log, false)));
    let other = registry.create(Other(1));
    assert_eq!(size_of_val(&other), 1);
    let room = registry.create(Room("r"));
    println!("J7 static: scope of a type outside the join = {} byte(s); scope of a joined Room = {} bytes (Room alone {})", size_of_val(&other), size_of_val(&room), size_of::<Room>());
}
