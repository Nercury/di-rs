//! The arena route to several parents (crate `space`, design-independent) on attach-lean-erased:
//! the space owns `di::Scope<P>` values; the join constructor gets `&mut` to both.
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Builder, Scope};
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
    let mut builder = Builder::new();
    let l = log.clone();
    builder.attach(move |_, _: &mut Room| Note("room-child", l.clone()));
    let registry = builder.build();

    let mut rules = Rules::default();
    let l = log.clone();
    rules.join(move |room: &mut Scope<Room>, guest: &mut Scope<Guest>| {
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
    println!("S1 lean-erased: removing the room: {order:?}");
    assert_eq!(order, ["end hall/bob", "drop room-child", "room hall dropped"]);
    assert!(space.get_mut(hall).is_none(), "a stale handle finds nothing");
    let _ = bob;
}

/// S2. This direction changes a parent's behaviour by installing hooks in it. A join product that
/// does so for the OLDER parent leaves its hook behind when it dies: the scenario's Window has no
/// way to take a hook out again (di 0.2, observed behaviour 5, in a new form).
#[test]
fn s2_hooks_installed_by_products_outlive_them() {
    use core::Window;
    use std::cell::Cell;

    struct Tab;
    struct Badge(#[allow(dead_code)] Rc<()>);

    let calls = Rc::new(Cell::new(0u32));
    let registry = Builder::new().build();
    let mut rules = Rules::default();
    let counted = calls.clone();
    rules.join(move |window: &mut Scope<Window>, _tab: &mut Scope<Tab>| {
        let alive = Rc::new(());
        let seen = Rc::downgrade(&alive);
        let counted = counted.clone();
        window.on_render(move |out| {
            counted.set(counted.get() + 1);
            if seen.upgrade().is_some() {
                out.push_str("tab");
            }
        });
        Badge(alive)
    });
    let mut space = Space::new(&rules);
    let window = space.adopt(registry.create(Window::new("main")));
    for _ in 0..1000 {
        let tab = space.adopt(registry.create(Tab));
        drop(space.remove(tab));
    }
    assert_eq!(space.products(), 0);
    let rendered = space.get_mut(window).unwrap().render();
    println!("S2 lean-erased: 1000 tabs came and went; one render ran {} dead hooks and shows {rendered:?}", calls.get());
    assert_eq!(calls.get(), 1000);
    assert_eq!(rendered, "main 800x600 light");
}
