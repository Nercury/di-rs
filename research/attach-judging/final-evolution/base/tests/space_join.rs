//! Several parents, the arena route (crate `space` of ../evolution, design-independent), on the
//! UNCHANGED di of research/attach: the space owns `di::Scope<P>` values, the join constructor
//! gets `&mut` to both scopes.
//!
//! S1 repeats the probe that ran on the four candidates. S2 to S5 are new and ask the question of
//! the plan's step 2: with hooks kept in the registry, can a join product take part in the
//! behaviour of both parents, and what is missing for that?

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use di::{Builder, Event, EventMut, Scope};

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

fn room(name: &'static str, log: &Log) -> Room {
    Room { name, visits: 0, log: log.clone() }
}
fn guest(name: &'static str) -> Guest {
    Guest { name, rooms: 0 }
}

#[test]
fn s1_join_with_mut_access_to_both_parents() {
    use space::{Rules, Space};

    let log = Log::default();
    let mut builder = Builder::new();
    let l = log.clone();
    builder.attach(move |_, _: &mut Room| Note("room-child", l.clone()));
    let registry = builder.build();
    let cx = registry.cx();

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
    let hall = space.adopt(cx.create(room("hall", &log)));
    let ann = space.adopt(cx.create(guest("ann")));
    assert_eq!(space.get_mut(hall).unwrap().visits, 1);
    assert_eq!(space.get_mut(ann).unwrap().rooms, 1);
    assert_eq!(space.products(), 1);

    // A failing join constructor: no zombie instance, no zombie product, space usable.
    let failed = catch_unwind(AssertUnwindSafe(|| space.adopt(cx.create(guest("bomb")))));
    assert!(failed.is_err());
    assert_eq!(space.products(), 1);
    let bob = space.adopt(cx.create(guest("bob")));
    assert_eq!(space.products(), 2);
    take(&log);

    // The product dies with either parent, before that parent's own children.
    drop(space.remove(ann));
    assert_eq!(take(&log), ["end hall/ann"]);
    drop(space.remove(hall));
    let order = take(&log);
    println!("S1 attach: removing the room: {order:?}");
    assert_eq!(order, ["end hall/bob", "drop room-child", "room hall dropped"]);
    assert!(space.get_mut(hall).is_none(), "a stale handle finds nothing");
    let _ = bob;
}

/// Shared event of `Room`: who is visiting?
enum RollCall {}
impl Event for RollCall {
    type Parent = Room;
    type Args<'a> = &'a mut Vec<String>;
}

/// Exclusive event of `Guest`: the guest says a word.
enum Speak {}
impl EventMut for Speak {
    type Parent = Guest;
    type Args<'a> = ();
}

/// S2. A product of the arena is outside both scopes. The registry is locked, so the product
/// cannot register a hook, and the hooks that exist are lent the parent and one child of the
/// scope: the product is never called. Emitting on the scope does not reach it.
#[test]
fn s2_a_product_in_the_pair_table_is_outside_the_dispatch() {
    use space::{Rules, Space};

    struct Present(#[allow(dead_code)] Rc<RefCell<u32>>);
    let log = Log::default();
    let registry = Builder::new().build();
    let cx = registry.cx();
    let made = Rc::new(RefCell::new(0));

    let mut rules = Rules::default();
    let counter = made.clone();
    rules.join(move |_: &mut Scope<Room>, _: &mut Scope<Guest>| {
        *counter.borrow_mut() += 1;
        Present(counter.clone())
    });
    let mut space = Space::new(&rules);
    let hall = space.adopt(cx.create(room("hall", &log)));
    let _ann = space.adopt(cx.create(guest("ann")));
    assert_eq!((space.products(), *made.borrow()), (1, 1));

    let mut present = Vec::new();
    space.get_mut(hall).unwrap().emit::<RollCall>(cx, &mut &mut present);
    println!("S2 attach: a room with one visit answers the roll call with {present:?}");
    assert!(present.is_empty(), "nothing in di leads from the room's scope to the product");
}

/// The join's state on the room's side: a regular child, attached at registration like any mod,
/// that holds what the room knows of its visits.
#[derive(Default)]
struct Visitors(Vec<(&'static str, u32)>);

/// The join's state on the guest's side.
#[derive(Default)]
struct Hosts(Vec<&'static str>);

/// What the join's crate registers in di: one collection child per parent type, with the hooks
/// that make the products take part in each parent's behaviour.
fn register_visits(builder: &mut Builder) {
    builder.attach(|_, _: &mut Room| Visitors::default()).on::<RollCall>(|_, room, visitors, present| {
        for (guest, words) in &visitors.0 {
            present.push(format!("{}/{guest} ({words} words)", room.name));
        }
    });
    builder.attach(|_, _: &mut Guest| Hosts::default()).on_mut::<Speak>(|_, guest, hosts, ()| {
        guest.rooms = hosts.0.len() as u32;
    });
}

/// S3. The way that needs nothing new in di: the join keeps its per-parent state in a child that
/// a regular mod attached, and the arena's constructor, which has `&mut` to both scopes, writes
/// into those children. The product takes part in the behaviour of both parents and its state is
/// lent by the scope, as for any mod. But with the arena as it is, nothing takes the entry out
/// again when the partner dies: `Drop` of the product cannot reach the parents.
#[test]
fn s3_products_as_entries_of_a_collection_child_go_stale_without_an_undo() {
    use space::{Rules, Space};

    let log = Log::default();
    let mut builder = Builder::new();
    register_visits(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();

    let mut rules = Rules::default();
    rules.join(|room: &mut Scope<Room>, guest: &mut Scope<Guest>| {
        let (name, host) = (guest.name, room.name);
        room.child_mut::<Visitors>().expect("register_visits ran").0.push((name, 0));
        guest.child_mut::<Hosts>().expect("register_visits ran").0.push(host);
    });
    let mut space = Space::new(&rules);
    let hall = space.adopt(cx.create(room("hall", &log)));
    for _ in 0..1000 {
        let visitor = space.adopt(cx.create(guest("someone")));
        drop(space.remove(visitor));
    }
    let mut present = Vec::new();
    space.get_mut(hall).unwrap().emit::<RollCall>(cx, &mut &mut present);
    println!("S3 attach: 1000 guests came and went; the roll call lists {} visits", present.len());
    assert_eq!(present.len(), 1000, "dead entries: the old dead hooks in a new form");
}

/// S4. The same with the one thing the arena lacked (crate `space-undo`): a callback that ends a
/// product while both parents are still alive. Nothing in di changed. The product takes part in
/// the behaviour of both parents, the state is plain data lent by each scope, and nothing is left
/// behind.
#[test]
fn s4_with_an_undo_the_join_is_clean_on_the_unchanged_di() {
    use space_undo::{Rules, Space};

    let log = Log::default();
    let mut builder = Builder::new();
    register_visits(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();

    let mut rules = Rules::default();
    let l = log.clone();
    rules.join_undo(
        move |room: &mut Scope<Room>, guest: &mut Scope<Guest>| {
            let (name, host) = (guest.name, room.name);
            room.child_mut::<Visitors>().expect("register_visits ran").0.push((name, 0));
            guest.child_mut::<Hosts>().expect("register_visits ran").0.push(host);
            Visit(format!("{host}/{name}"), l.clone())
        },
        |room, guest, visit| {
            let (name, host) = (guest.name, room.name);
            room.child_mut::<Visitors>().expect("register_visits ran").0.retain(|(guest, _)| *guest != name);
            guest.child_mut::<Hosts>().expect("register_visits ran").0.retain(|room| *room != host);
            drop(visit);
        },
    );
    let mut space = Space::new(&rules);
    let hall = space.adopt(cx.create(room("hall", &log)));
    let ann = space.adopt(cx.create(guest("ann")));
    for _ in 0..1000 {
        let visitor = space.adopt(cx.create(guest("someone")));
        drop(space.remove(visitor));
    }
    take(&log);

    // The guest's behaviour sees the product's state on its side...
    let ann_scope = space.get_mut(ann).unwrap();
    ann_scope.emit_mut::<Speak>(cx, &mut ());
    assert_eq!(ann_scope.rooms, 1);
    // ...and the room's behaviour sees it on the room's side.
    let mut present = Vec::new();
    space.get_mut(hall).unwrap().emit::<RollCall>(cx, &mut &mut present);
    println!("S4 attach: after 1000 guests came and went, the roll call lists {present:?}");
    assert_eq!(present, ["hall/ann (0 words)"]);

    // Either parent ends the product; the survivor's side is cleaned while both are alive.
    drop(space.remove(hall));
    assert_eq!(take(&log), ["end hall/ann", "room hall dropped"]);
    let ann_scope = space.get_mut(ann).unwrap();
    assert!(ann_scope.child::<Hosts>().unwrap().0.is_empty());
}

/// S5. What stays out of reach on this route: ONE product value whose state the behaviour of both
/// parents changes. The guest's hook is lent the guest and the guest's child; the words a guest
/// says cannot be counted in the room's `Visitors`, which another scope owns. State lent by its
/// owner has one owner. A value that hooks of two parents both write is a shared cell again
/// (`Rc<Cell<_>>` here, `Arc` and atomics once scopes move between threads), or the write has to
/// travel through whoever owns both scopes.
#[test]
fn s5_one_product_written_by_the_hooks_of_both_parents_needs_a_shared_cell() {
    use std::cell::Cell;

    use space_undo::{Rules, Space};

    #[derive(Default)]
    struct VisitorsShared(Vec<(&'static str, Rc<Cell<u32>>)>);
    #[derive(Default)]
    struct HostsShared(Vec<Rc<Cell<u32>>>);

    let log = Log::default();
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Room| VisitorsShared::default()).on::<RollCall>(|_, room, visitors, present| {
        for (guest, words) in &visitors.0 {
            present.push(format!("{}/{guest} ({} words)", room.name, words.get()));
        }
    });
    builder.attach(|_, _: &mut Guest| HostsShared::default()).on_mut::<Speak>(|_, _, hosts, ()| {
        for words in &hosts.0 {
            words.set(words.get() + 1);
        }
    });
    let registry = builder.build();
    let cx = registry.cx();

    let mut rules = Rules::default();
    rules.join(|room: &mut Scope<Room>, guest: &mut Scope<Guest>| {
        let words = Rc::new(Cell::new(0));
        let name = guest.name;
        room.child_mut::<VisitorsShared>().unwrap().0.push((name, words.clone()));
        guest.child_mut::<HostsShared>().unwrap().0.push(words);
    });
    let mut space = Space::new(&rules);
    let hall = space.adopt(cx.create(room("hall", &log)));
    let ann = space.adopt(cx.create(guest("ann")));
    space.get_mut(ann).unwrap().emit_mut::<Speak>(cx, &mut ());
    space.get_mut(ann).unwrap().emit_mut::<Speak>(cx, &mut ());
    let mut present = Vec::new();
    space.get_mut(hall).unwrap().emit::<RollCall>(cx, &mut &mut present);
    println!("S5 attach: {present:?}");
    assert_eq!(present, ["hall/ann (2 words)"]);
}
