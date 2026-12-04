// EVO: a patched copy of ../../evolution/space/src/lib.rs (see ../Cargo.toml). The one change is a
// callback that ends a product while both of its parents are still alive (search for `EVO`).
//! JUDGE probe: the plan's other option for several parents, "a generational arena with a pair
//! table" and disjoint `&mut` access. It knows nothing about any of the four di designs: a
//! `Space` owns arbitrary `'static` values (for a di design: whatever its `create` returns),
//! hands out handles, and runs join constructors `Fn(&mut A, &mut B) -> C` for every pair of a
//! live `A` and a live `B`. A product is owned by the space, keyed by the pair, and dropped when
//! either side is removed, before that side's own value.
//!
//! No `Rc`, no `RefCell`, no `Weak`, no `unsafe`. The price is the handle: the holder no longer
//! owns the value, every access goes through `&mut Space`, and removal is explicit.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::mem::DropGuard;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Id {
    index: u32,
    generation: u32,
}

/// The address of a value of type `S` in a space.
pub struct Handle<S> {
    id: Id,
    kind: PhantomData<fn() -> S>,
}
impl<S> Clone for Handle<S> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<S> Copy for Handle<S> {}

struct Arena<S> {
    slots: Vec<(u32, Option<S>)>,
    free: Vec<u32>,
}

impl<S> Arena<S> {
    fn insert(&mut self, value: S) -> Id {
        match self.free.pop() {
            Some(index) => {
                let slot = &mut self.slots[index as usize];
                slot.1 = Some(value);
                Id { index, generation: slot.0 }
            }
            None => {
                self.slots.push((0, Some(value)));
                Id { index: self.slots.len() as u32 - 1, generation: 0 }
            }
        }
    }

    fn get_mut(&mut self, id: Id) -> Option<&mut S> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.0 == id.generation { slot.1.as_mut() } else { None }
    }

    fn take(&mut self, id: Id) -> Option<S> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.0 != id.generation {
            return None;
        }
        let value = slot.1.take()?;
        slot.0 += 1;
        self.free.push(id.index);
        Some(value)
    }

    fn live(&mut self) -> impl Iterator<Item = (Id, &mut S)> {
        self.slots
            .iter_mut()
            .enumerate()
            .filter_map(|(index, slot)| Some((Id { index: index as u32, generation: slot.0 }, slot.1.as_mut()?)))
    }
}

struct Pair {
    a: (TypeId, Id),
    b: (TypeId, Id),
    product: Box<dyn Any>,
    /// EVO: the rule that made the product, to end it.
    rule: usize,
}

type Arenas = HashMap<TypeId, Box<dyn Any>>;

trait Rule {
    fn sides(&self) -> (TypeId, TypeId);
    /// Runs the constructor for the new instance against every live partner.
    fn pair(&self, arenas: &mut Arenas, new_side: TypeId, new: Id, pairs: &mut Vec<Pair>, rule: usize);
    /// EVO: ends a product while both of its parents are still in their arenas.
    fn unpair(&self, arenas: &mut Arenas, a: Id, b: Id, product: Box<dyn Any>);
}

struct Join<A, B, C, F, U>(F, U, PhantomData<fn(&mut A, &mut B) -> C>);

impl<A: 'static, B: 'static, C: 'static, F: Fn(&mut A, &mut B) -> C, U: Fn(&mut A, &mut B, C)> Rule for Join<A, B, C, F, U> {
    fn sides(&self) -> (TypeId, TypeId) {
        (TypeId::of::<A>(), TypeId::of::<B>())
    }

    fn pair(&self, arenas: &mut Arenas, new_side: TypeId, new: Id, pairs: &mut Vec<Pair>, rule: usize) {
        let (side_a, side_b) = self.sides();
        // The two arenas are different map entries, so both can be borrowed mutably at once.
        let [Some(arena_a), Some(arena_b)] = arenas.get_disjoint_mut([&side_a, &side_b]) else { return };
        let arena_a = arena_a.downcast_mut::<Arena<A>>().expect("an arena is stored under its value type");
        let arena_b = arena_b.downcast_mut::<Arena<B>>().expect("an arena is stored under its value type");
        if new_side == side_a {
            let Some(a) = arena_a.get_mut(new) else { return };
            for (id, b) in arena_b.live() {
                let product = (self.0)(a, b);
                pairs.push(Pair { a: (side_a, new), b: (side_b, id), product: Box::new(product), rule });
            }
        } else {
            let Some(b) = arena_b.get_mut(new) else { return };
            for (id, a) in arena_a.live() {
                let product = (self.0)(a, b);
                pairs.push(Pair { a: (side_a, id), b: (side_b, new), product: Box::new(product), rule });
            }
        }
    }

    fn unpair(&self, arenas: &mut Arenas, a: Id, b: Id, product: Box<dyn Any>) {
        let (side_a, side_b) = self.sides();
        let Ok(product) = product.downcast::<C>() else { return };
        let [Some(arena_a), Some(arena_b)] = arenas.get_disjoint_mut([&side_a, &side_b]) else { return };
        let arena_a = arena_a.downcast_mut::<Arena<A>>().expect("an arena is stored under its value type");
        let arena_b = arena_b.downcast_mut::<Arena<B>>().expect("an arena is stored under its value type");
        if let (Some(a), Some(b)) = (arena_a.get_mut(a), arena_b.get_mut(b)) {
            (self.1)(a, b, *product);
        }
    }
}

/// The join rules. In a di design these would be registered next to the mods, by the crate that
/// owns the join, and the locked registry would hand them to every space.
#[derive(Default)]
pub struct Rules(Vec<Box<dyn Rule>>);

impl Rules {
    pub fn join<A: 'static, B: 'static, C: 'static>(&mut self, constructor: impl Fn(&mut A, &mut B) -> C + 'static) {
        self.join_undo(constructor, |_, _, product| drop(product));
    }

    /// EVO: a join whose product is ended by `undo`, which gets both parents once more. It runs
    /// when either parent is removed (before that parent's own value goes), when a later join
    /// constructor of the same adopt panics, and when the space is dropped.
    pub fn join_undo<A: 'static, B: 'static, C: 'static>(
        &mut self,
        constructor: impl Fn(&mut A, &mut B) -> C + 'static,
        undo: impl Fn(&mut A, &mut B, C) + 'static,
    ) {
        assert!(
            TypeId::of::<A>() != TypeId::of::<B>(),
            "space: `{}` joined with itself is not supported by this probe",
            type_name::<A>()
        );
        let duplicate = self.0.iter().any(|rule| rule.sides() == (TypeId::of::<A>(), TypeId::of::<B>()));
        assert!(!duplicate, "space: `{}` and `{}` are already joined", type_name::<A>(), type_name::<B>());
        self.0.push(Box::new(Join(constructor, undo, PhantomData)));
    }
}

/// Owns the instances that take part in joins, and the products.
pub struct Space<'r> {
    rules: &'r Rules,
    arenas: Arenas,
    pairs: Vec<Pair>,
}

impl<'r> Space<'r> {
    pub fn new(rules: &'r Rules) -> Self {
        Space { rules, arenas: HashMap::new(), pairs: Vec::new() }
    }

    /// Takes ownership of `value` and builds its products with every live partner. If a join
    /// constructor panics, the products built for `value` so far are dropped, then `value`.
    pub fn adopt<S: 'static>(&mut self, value: S) -> Handle<S> {
        let side = TypeId::of::<S>();
        let arena = self.arenas.entry(side).or_insert_with(|| Box::new(Arena::<S> { slots: Vec::new(), free: Vec::new() }));
        let id = arena.downcast_mut::<Arena<S>>().expect("an arena is stored under its value type").insert(value);
        let handle = Handle { id, kind: PhantomData };

        let rules = self.rules;
        let mut rollback = DropGuard::new(&mut *self, |space| drop(space.remove(handle)));
        for (index, rule) in rules.0.iter().enumerate() {
            let (a, b) = rule.sides();
            if side == a || side == b {
                let space = &mut **rollback;
                rule.pair(&mut space.arenas, side, id, &mut space.pairs, index);
            }
        }
        let _ = DropGuard::dismiss(rollback);
        handle
    }

    pub fn get_mut<S: 'static>(&mut self, handle: Handle<S>) -> Option<&mut S> {
        self.arenas.get_mut(&TypeId::of::<S>())?.downcast_mut::<Arena<S>>()?.get_mut(handle.id)
    }

    /// Drops the products this value takes part in, newest first, and returns the value.
    pub fn remove<S: 'static>(&mut self, handle: Handle<S>) -> Option<S> {
        let key = (TypeId::of::<S>(), handle.id);
        let mut index = self.pairs.len();
        while index > 0 {
            index -= 1;
            if self.pairs[index].a == key || self.pairs[index].b == key {
                let pair = self.pairs.remove(index);
                self.rules.0[pair.rule].unpair(&mut self.arenas, pair.a.1, pair.b.1, pair.product);
            }
        }
        self.arenas.get_mut(&key.0)?.downcast_mut::<Arena<S>>()?.take(handle.id)
    }

    pub fn products(&self) -> usize {
        self.pairs.len()
    }
}

impl Drop for Space<'_> {
    /// Products first, newest first; the values in the arenas follow as fields.
    fn drop(&mut self) {
        while let Some(pair) = self.pairs.pop() {
            self.rules.0[pair.rule].unpair(&mut self.arenas, pair.a.1, pair.b.1, pair.product);
        }
    }
}
