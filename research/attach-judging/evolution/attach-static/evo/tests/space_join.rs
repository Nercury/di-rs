//! The arena route to several parents (crate `space`, design-independent) on attach-static:
//! the space owns `di::Scope<P, K>` values, whose type spells the children; the join constructor gets `&mut` to both.
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Create, Registry, Scope};
use space::{Rules, Space};

type Log = Rc<RefCell<Vec<String>>>;
fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

struct Room {
    name: &'static str,
    visits: u32,
    log: Log,
}
struct Guest {
    name: &'static str,
    rooms: u32,
}
impl Drop for Room {
    fn drop(&mut self) {
        self.log.borrow_mut().push(format!("room {} dropped", self.name));
    }
}
struct Note(&'static str, Log);
impl Drop for Note {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("drop {}", self.0));
    }
}
struct Visit(String, Log);
impl Drop for Visit {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("end {}", self.0));
    }
}

#[test]
fn s1_join_with_mut_access_to_both_parents() {
    let log = Log::default();
    let l = log.clone();
    let registry = Registry::new()
        .with(di::parent::<Room>())
        .with(di::parent::<Guest>())
        .with(di::attach::<Room, _>(di::mod_fn(move |_: &mut Room| Note("room-child", l.clone()))));
    // The join is registered for concrete scope types. They contain the list of children, so
    // whoever writes this line has to know every mod of Room and Guest in this app.
    type RoomScope = Scope<Room, (Note, ())>;
    type GuestScope = Scope<Guest, ()>;

    let mut rules = Rules::default();
    let l = log.clone();
    rules.join(move |room: &mut RoomScope, guest: &mut GuestScope| {
        if guest.name == "bomb" {
            panic!("the join constructor failed");
        }
        room.visits += 1; // patches the OLDER parent as well
        guest.rooms += 1;
        Visit(format!("{}/{}", room.name, guest.name), l.clone())
    });

    let mut space = Space::new(&rules);
    let hall = space.adopt(registry.create(Room { name: "hall", visits: 0, log: log.clone() }));
    let ann = space.adopt(registry.create(Guest { name: "ann", rooms: 0 }));
    assert_eq!(space.get_mut(hall).unwrap().visits, 1);
    assert_eq!(space.get_mut(ann).unwrap().rooms, 1);
    assert_eq!(space.products(), 1);

    // A failing join constructor: no zombie instance, no zombie product, space usable.
    let failed = catch_unwind(AssertUnwindSafe(|| space.adopt(registry.create(Guest { name: "bomb", rooms: 0 }))));
    assert!(failed.is_err());
    assert_eq!(space.products(), 1);
    let bob = space.adopt(registry.create(Guest { name: "bob", rooms: 0 }));
    assert_eq!(space.products(), 2);
    take(&log);

    // The product dies with either parent, before that parent's own children.
    drop(space.remove(ann));
    assert_eq!(take(&log), ["end hall/ann"]);
    drop(space.remove(hall));
    let order = take(&log);
    println!("S1 static: removing the room: {order:?}");
    assert_eq!(order, ["end hall/bob", "drop room-child", "room hall dropped"]);
    assert!(space.get_mut(hall).is_none(), "a stale handle finds nothing");
    let _ = bob;
}
