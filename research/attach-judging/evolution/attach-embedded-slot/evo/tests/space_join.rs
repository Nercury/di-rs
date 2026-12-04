//! The arena route to several parents (crate `space`, design-independent) on attach-embedded-slot:
//! the space owns the parents themselves (`Hosted<T>` here; a type with its own slot works alike); the join constructor gets `&mut` to both.
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Hosted, Registry};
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
    let mut registry = Registry::new();
    let l = log.clone();
    registry.attach(move |_, _: &mut Hosted<Room>| Note("room-child", l.clone()));

    let mut rules = Rules::default();
    let l = log.clone();
    rules.join(move |room: &mut Hosted<Room>, guest: &mut Hosted<Guest>| {
        if guest.name == "bomb" {
            panic!("the join constructor failed");
        }
        room.visits += 1; // patches the OLDER parent as well
        guest.rooms += 1;
        Visit(format!("{}/{}", room.name, guest.name), l.clone())
    });

    let mut space = Space::new(&rules);
    let hall = space.adopt(registry.host(Room { name: "hall", visits: 0, log: log.clone() }));
    let ann = space.adopt(registry.host(Guest { name: "ann", rooms: 0 }));
    assert_eq!(space.get_mut(hall).unwrap().visits, 1);
    assert_eq!(space.get_mut(ann).unwrap().rooms, 1);
    assert_eq!(space.products(), 1);

    // A failing join constructor: no zombie instance, no zombie product, space usable.
    let failed = catch_unwind(AssertUnwindSafe(|| space.adopt(registry.host(Guest { name: "bomb", rooms: 0 }))));
    assert!(failed.is_err());
    assert_eq!(space.products(), 1);
    let bob = space.adopt(registry.host(Guest { name: "bob", rooms: 0 }));
    assert_eq!(space.products(), 2);
    take(&log);

    // The product dies with either parent, before that parent's own children.
    drop(space.remove(ann));
    assert_eq!(take(&log), ["end hall/ann"]);
    drop(space.remove(hall));
    let order = take(&log);
    println!("S1 embedded-slot: removing the room: {order:?}");
    assert_eq!(order, ["end hall/bob", "drop room-child", "room hall dropped"]);
    assert!(space.get_mut(hall).is_none(), "a stale handle finds nothing");
    let _ = bob;
}
