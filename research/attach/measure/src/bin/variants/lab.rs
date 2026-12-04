//! The mechanisms `di` could have used for the details the design left open, reduced to what a
//! measurement needs: three ways to keep the children of a scope, two ways to drop a chain, two
//! ways for a hook to find its child, and three ways to find the hooks of an event.
//!
//! The first of each group is what `di` does; `di` itself is measured next to them.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// A child of the lab: eight bytes, one type per number so that children can be told apart.
pub struct Val<const N: usize>(pub u64);

/// Boxes child number `index` (0 to 7) with `seed` as its value.
fn val(index: usize, seed: u64) -> Box<dyn Any> {
    match index {
        0 => Box::new(Val::<0>(seed)),
        1 => Box::new(Val::<1>(seed)),
        2 => Box::new(Val::<2>(seed)),
        3 => Box::new(Val::<3>(seed)),
        4 => Box::new(Val::<4>(seed)),
        5 => Box::new(Val::<5>(seed)),
        6 => Box::new(Val::<6>(seed)),
        _ => Box::new(Val::<7>(seed)),
    }
}

type Link = Option<Box<Node<dyn Any>>>;

/// A child and the link to the next node, in one allocation.
pub struct Node<C: ?Sized> {
    next: Link,
    value: C,
}

fn node(index: usize, seed: u64) -> Box<Node<dyn Any>> {
    match index {
        0 => Box::new(Node { next: None, value: Val::<0>(seed) }),
        1 => Box::new(Node { next: None, value: Val::<1>(seed) }),
        2 => Box::new(Node { next: None, value: Val::<2>(seed) }),
        3 => Box::new(Node { next: None, value: Val::<3>(seed) }),
        4 => Box::new(Node { next: None, value: Val::<4>(seed) }),
        5 => Box::new(Node { next: None, value: Val::<5>(seed) }),
        6 => Box::new(Node { next: None, value: Val::<6>(seed) }),
        _ => Box::new(Node { next: None, value: Val::<7>(seed) }),
    }
}

/// A hook in erased form: it gets its child as the scope stores it.
pub type Call = dyn Fn(&dyn Any, &mut u64);

/// A hook as a registry would keep it: the slot of its child and an erased call.
pub struct Hook {
    pub slot: u32,
    pub call: Box<Call>,
}

/// A way to keep the children of one scope. Every variant drops them newest first.
pub trait Children {
    const NAME: &'static str;

    /// Stores children 0 to `count - 1`, in that order, the way a create would.
    fn build(count: usize, seed: u64) -> Self;

    /// Calls every hook with the child in its slot. The hooks are in the order of their slots.
    fn dispatch(&self, hooks: &[Hook], sum: &mut u64);
}

/// What `di` does: a chain from the oldest child to the newest, filled through a cursor on its
/// last link, reversed when it is dropped.
pub struct OldestFirst {
    oldest: Link,
}

impl Children for OldestFirst {
    const NAME: &'static str = "chain, oldest first";

    fn build(count: usize, seed: u64) -> Self {
        let mut chain = OldestFirst { oldest: None };
        let mut tail = &mut chain.oldest;
        for index in 0..count {
            tail = &mut tail.insert(node(index, seed)).next;
        }
        chain
    }

    fn dispatch(&self, hooks: &[Hook], sum: &mut u64) {
        let mut node = self.oldest.as_deref();
        let mut at = 0;
        for hook in hooks {
            while at < hook.slot {
                node = node.and_then(|node| node.next.as_deref());
                at += 1;
            }
            if let Some(node) = node {
                (hook.call)(&node.value, sum);
            }
        }
    }
}

impl OldestFirst {
    /// The other way for a hook to find its child: every hook searches the chain for its type.
    pub fn dispatch_by_type(&self, hooks: &[TypedHook], sum: &mut u64) {
        for hook in hooks {
            (hook.0)(self, sum);
        }
    }

    pub fn find<C: 'static>(&self) -> Option<&C> {
        let mut link = &self.oldest;
        while let Some(node) = link {
            if let Some(child) = node.value.downcast_ref() {
                return Some(child);
            }
            link = &node.next;
        }
        None
    }
}

/// A hook that finds its child itself, in erased form.
pub type FindingCall = dyn Fn(&OldestFirst, &mut u64);

/// A hook that finds its child itself.
pub struct TypedHook(pub Box<FindingCall>);

impl Drop for OldestFirst {
    fn drop(&mut self) {
        let mut newest = None;
        let mut rest = self.oldest.take();
        while let Some(mut node) = rest {
            rest = std::mem::replace(&mut node.next, newest);
            newest = Some(node);
        }
        drop_from_newest(newest);
    }
}

/// The chain of `attach-lean-erased`: every node links to the child attached before it. Nothing
/// to reverse when it is dropped, but the child in slot 0 is the farthest from the head.
pub struct NewestFirst {
    newest: Link,
}

impl Children for NewestFirst {
    const NAME: &'static str = "chain, newest first";

    fn build(count: usize, seed: u64) -> Self {
        let mut chain = NewestFirst { newest: None };
        for index in 0..count {
            let mut node = node(index, seed);
            node.next = chain.newest.take();
            chain.newest = Some(node);
        }
        chain
    }

    fn dispatch(&self, hooks: &[Hook], sum: &mut u64) {
        let mut count = 0;
        let mut link = &self.newest;
        while let Some(node) = link {
            count += 1;
            link = &node.next;
        }
        // Slots grow from hook to hook, so the walk from the newest child starts over each time.
        for hook in hooks {
            let mut node = self.newest.as_deref();
            for _ in hook.slot + 1..count {
                node = node.and_then(|node| node.next.as_deref());
            }
            if let Some(node) = node {
                (hook.call)(&node.value, sum);
            }
        }
    }
}

impl Drop for NewestFirst {
    fn drop(&mut self) {
        drop_from_newest(self.newest.take());
    }
}

/// Drops a chain from its newest child, as `di` does: what is still to go waits in a guard that
/// goes on with it if a drop panics.
fn drop_from_newest(newest: Link) {
    struct Rest(Link);
    impl Drop for Rest {
        #[inline]
        fn drop(&mut self) {
            if self.0.is_some() {
                drop_from_newest(self.0.take());
            }
        }
    }
    let mut rest = Rest(newest);
    while let Some(mut node) = rest.0.take() {
        rest.0 = node.next.take();
        drop(node);
    }
}

/// The drop loop `di` had first: a guard per child instead of one per chain.
pub struct GuardPerChild {
    newest: Link,
}

impl GuardPerChild {
    pub fn build(count: usize, seed: u64) -> Self {
        GuardPerChild { newest: NewestFirst::build(count, seed).newest.take() }
    }
}

impl Drop for GuardPerChild {
    fn drop(&mut self) {
        while let Some(mut node) = self.newest.take() {
            let mut older = GuardPerChild { newest: node.next.take() };
            drop(node);
            self.newest = older.newest.take();
        }
    }
}

/// The shape of the 2015 proof of concept and of `attach-components`: a vector of boxed
/// children. Any slot is one index away, and the vector is one more allocation per scope.
pub struct Boxes(Vec<Box<dyn Any>>);

impl Children for Boxes {
    const NAME: &'static str = "vector of boxes";

    fn build(count: usize, seed: u64) -> Self {
        let mut boxes = Boxes(Vec::new());
        for index in 0..count {
            boxes.0.push(val(index, seed));
        }
        boxes
    }

    fn dispatch(&self, hooks: &[Hook], sum: &mut u64) {
        for hook in hooks {
            if let Some(child) = self.0.get(hook.slot as usize) {
                (hook.call)(&**child, sum);
            }
        }
    }
}

impl Drop for Boxes {
    fn drop(&mut self) {
        while let Some(newest) = self.0.pop() {
            drop(newest);
        }
    }
}

/// An oldest-first chain left to its drop glue: the cheapest drop there is, in the wrong order
/// (oldest first) and with one stack frame per child.
pub struct Glue {
    oldest: Link,
}

impl Glue {
    pub fn build(count: usize, seed: u64) -> Self {
        let mut chain = Glue { oldest: None };
        let mut tail = &mut chain.oldest;
        for index in 0..count {
            tail = &mut tail.insert(node(index, seed)).next;
        }
        chain
    }
}

/// The hook of the child in `slot`, in the two forms.
pub fn hooks(slots: &[u32]) -> (Vec<Hook>, Vec<TypedHook>) {
    fn pair<const N: usize>(slot: u32) -> (Hook, TypedHook) {
        (
            Hook {
                slot,
                call: Box::new(|child, sum| {
                    if let Some(val) = child.downcast_ref::<Val<N>>() {
                        *sum += val.0;
                    }
                }),
            },
            TypedHook(Box::new(|children, sum| {
                if let Some(val) = children.find::<Val<N>>() {
                    *sum += val.0;
                }
            })),
        )
    }
    slots
        .iter()
        .map(|&slot| match slot {
            0 => pair::<0>(slot),
            1 => pair::<1>(slot),
            2 => pair::<2>(slot),
            3 => pair::<3>(slot),
            4 => pair::<4>(slot),
            5 => pair::<5>(slot),
            6 => pair::<6>(slot),
            _ => pair::<7>(slot),
        })
        .unzip()
}

/// Passes the 64 bits that `TypeId` feeds to its hasher straight through, as `di` does.
#[derive(Default)]
pub struct IdHasher(u64);

impl Hasher for IdHasher {
    fn write_u64(&mut self, id: u64) {
        self.0 = id;
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

type Tables = HashMap<TypeId, Box<dyn Any>, BuildHasherDefault<IdHasher>>;

/// The hooks of one event, as a table a registry stores erased. `E` only tells the tables apart.
pub struct HooksOf<E>(pub Vec<u64>, std::marker::PhantomData<E>);

/// The mods of one parent type, likewise. Only there to fill the map.
pub struct ModsOf<P>(#[allow(dead_code)] Vec<u64>, std::marker::PhantomData<P>);

pub struct Parent<const N: usize>;
pub struct Event<const N: usize>;

/// What `di` does: every table of the registry in one map, under the `TypeId` of the table.
pub struct Flat(Tables);

impl Flat {
    /// Four parent types with mods and eight events with hooks.
    pub fn new() -> Flat {
        let mut tables = Tables::default();
        fn mods<const N: usize>(tables: &mut Tables) {
            tables
                .insert(TypeId::of::<ModsOf<Parent<N>>>(), Box::new(ModsOf::<Parent<N>>(vec![1], Default::default())));
        }
        fn hooks<const N: usize>(tables: &mut Tables) {
            tables
                .insert(TypeId::of::<HooksOf<Event<N>>>(), Box::new(HooksOf::<Event<N>>(vec![1], Default::default())));
        }
        mods::<0>(&mut tables);
        mods::<1>(&mut tables);
        mods::<2>(&mut tables);
        mods::<3>(&mut tables);
        hooks::<0>(&mut tables);
        hooks::<1>(&mut tables);
        hooks::<2>(&mut tables);
        hooks::<3>(&mut tables);
        hooks::<4>(&mut tables);
        hooks::<5>(&mut tables);
        hooks::<6>(&mut tables);
        hooks::<7>(&mut tables);
        Flat(tables)
    }

    #[inline]
    pub fn hooks<E: 'static>(&self) -> Option<&HooksOf<E>> {
        self.0.get(&TypeId::of::<HooksOf<E>>())?.downcast_ref()
    }
}

/// Everything registered for one parent type: the shape of `attach-components`.
pub struct Plan {
    /// Per event type that has hooks, its table.
    events: Vec<(TypeId, Box<dyn Any>)>,
}

impl Plan {
    /// A plan with the hooks of events `first` and `first + 1`.
    fn new(first: usize) -> Plan {
        fn hooks<const N: usize>() -> (TypeId, Box<dyn Any>) {
            (TypeId::of::<Event<N>>(), Box::new(HooksOf::<Event<N>>(vec![1], Default::default())))
        }
        let events = match first {
            0 => vec![hooks::<0>(), hooks::<1>()],
            2 => vec![hooks::<2>(), hooks::<3>()],
            4 => vec![hooks::<4>(), hooks::<5>()],
            _ => vec![hooks::<6>(), hooks::<7>()],
        };
        Plan { events }
    }

    /// The step a scope does that holds a pointer to its plan: no map, a scan and a downcast.
    #[inline]
    pub fn hooks<E: 'static>(&self) -> Option<&HooksOf<E>> {
        let id = TypeId::of::<E>();
        let (_, hooks) = self.events.iter().find(|(event, _)| *event == id)?;
        hooks.downcast_ref()
    }
}

/// One table per parent type, which holds the hooks of the events of that parent.
pub struct PerParent(Tables);

impl PerParent {
    /// The same four parent types and eight events, two events per parent.
    pub fn new() -> PerParent {
        let mut tables = Tables::default();
        tables.insert(TypeId::of::<Parent<0>>(), Box::new(Plan::new(0)));
        tables.insert(TypeId::of::<Parent<1>>(), Box::new(Plan::new(2)));
        tables.insert(TypeId::of::<Parent<2>>(), Box::new(Plan::new(4)));
        tables.insert(TypeId::of::<Parent<3>>(), Box::new(Plan::new(6)));
        PerParent(tables)
    }

    #[inline]
    pub fn plan<P: 'static>(&self) -> Option<&Plan> {
        self.0.get(&TypeId::of::<P>())?.downcast_ref()
    }
}
