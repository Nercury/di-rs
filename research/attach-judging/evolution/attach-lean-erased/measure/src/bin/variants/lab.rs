//! Registries assembled from interchangeable parts, so that one design choice can be measured at
//! a time: how the mods of a parent type are found ([`Lookup`]), where a scope keeps its children
//! ([`Store`]), and whether a mod is stored as a boxed closure ([`Lab`]) or as a function pointer
//! taken from a trait impl ([`FnLab`]).

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::marker::PhantomData;
use std::mem::{needs_drop, size_of};

/// Finds the table of a parent type.
pub trait Lookup: Default {
    /// The table under `key`, created with `new` when missing. Registration only.
    fn table_mut(&mut self, key: TypeId, new: fn() -> Box<dyn Any>) -> &mut Box<dyn Any>;
    fn get(&self, key: TypeId) -> Option<&dyn Any>;
}

/// `std`'s `HashMap` with its default hasher, SipHash 1-3. What the 2015 proof of concept uses.
#[derive(Default)]
pub struct Sip(HashMap<TypeId, Box<dyn Any>>);

impl Lookup for Sip {
    fn table_mut(&mut self, key: TypeId, new: fn() -> Box<dyn Any>) -> &mut Box<dyn Any> {
        self.0.entry(key).or_insert_with(new)
    }

    fn get(&self, key: TypeId) -> Option<&dyn Any> {
        self.0.get(&key).map(|table| &**table)
    }
}

/// `std`'s `HashMap` with a hasher that passes the `TypeId`'s own 64 hash bits through.
#[derive(Default)]
pub struct Identity(HashMap<TypeId, Box<dyn Any>, BuildHasherDefault<IdHasher>>);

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

impl Lookup for Identity {
    fn table_mut(&mut self, key: TypeId, new: fn() -> Box<dyn Any>) -> &mut Box<dyn Any> {
        self.0.entry(key).or_insert_with(new)
    }

    fn get(&self, key: TypeId) -> Option<&dyn Any> {
        self.0.get(&key).map(|table| &**table)
    }
}

/// A `Vec` kept sorted by `TypeId`, searched by bisection.
#[derive(Default)]
pub struct Sorted(Vec<(TypeId, Box<dyn Any>)>);

impl Lookup for Sorted {
    fn table_mut(&mut self, key: TypeId, new: fn() -> Box<dyn Any>) -> &mut Box<dyn Any> {
        let index = match self.0.binary_search_by_key(&key, |(id, _)| *id) {
            Ok(index) => index,
            Err(index) => {
                self.0.insert(index, (key, new()));
                index
            }
        };
        &mut self.0[index].1
    }

    fn get(&self, key: TypeId) -> Option<&dyn Any> {
        let index = self.0.binary_search_by_key(&key, |(id, _)| *id).ok()?;
        Some(&*self.0[index].1)
    }
}

/// Keeps the children of one scope and drops them newest first.
pub trait Store: Default {
    /// `expected` is the number of mods of the parent type, an upper bound for its children.
    fn push<C: 'static>(&mut self, child: C, expected: usize);
}

/// The proof of concept's storage: one buffer of boxes, sized for all children at the first push.
#[derive(Default)]
pub struct Boxes(Vec<Box<dyn Any>>);

impl Store for Boxes {
    fn push<C: 'static>(&mut self, child: C, expected: usize) {
        if self.0.capacity() == 0 {
            self.0.reserve_exact(expected);
        }
        self.0.push(Box::new(child));
    }
}

impl Drop for Boxes {
    fn drop(&mut self) {
        while let Some(child) = self.0.pop() {
            drop(child);
        }
    }
}

/// A chain of boxed nodes, newest child first: one allocation per child, none for the list.
#[derive(Default)]
pub struct Chain(Link);

type Link = Option<Box<Node<dyn Any>>>;

struct Node<C: ?Sized> {
    next: Link,
    #[allow(dead_code)] // held to be dropped
    child: C,
}

impl Store for Chain {
    fn push<C: 'static>(&mut self, child: C, _expected: usize) {
        self.0 = Some(Box::new(Node { next: self.0.take(), child }));
    }
}

impl Drop for Chain {
    fn drop(&mut self) {
        let mut link = self.0.take();
        while let Some(mut node) = link {
            link = node.next.take();
        }
    }
}

/// True when a child of type `C` has to be kept: it has a size or drop glue.
const fn kept<C>() -> bool {
    size_of::<C>() != 0 || needs_drop::<C>()
}

pub struct Scope<P, S> {
    #[allow(dead_code)] // held to be dropped, before the parent
    children: S,
    pub parent: P,
}

/// A registry whose mods are boxed closures over the typed parent.
pub struct Lab<L, S> {
    tables: L,
    store: PhantomData<fn() -> S>,
}

type Mod<L, S, P> = Box<dyn Fn(&Lab<L, S>, &mut P, &mut S, usize)>;

struct Mods<L, S, P>(Vec<Mod<L, S, P>>);

impl<L: Lookup + 'static, S: Store + 'static> Lab<L, S> {
    pub fn new() -> Self {
        Lab { tables: L::default(), store: PhantomData }
    }

    pub fn attach<P: 'static, C: 'static>(&mut self, constructor: impl Fn(&Self, &mut P) -> C + 'static) {
        let erased: Mod<L, S, P> = Box::new(move |lab, parent, children, expected| {
            let child = constructor(lab, parent);
            if kept::<C>() {
                children.push(child, expected);
            }
        });
        let table = self.tables.table_mut(TypeId::of::<P>(), || Box::new(Mods::<L, S, P>(Vec::new())));
        table.downcast_mut::<Mods<L, S, P>>().expect("table of P").0.push(erased);
    }

    pub fn create<P: 'static>(&self, parent: P) -> Scope<P, S> {
        let mut scope = Scope { children: S::default(), parent };
        if let Some(Mods(mods)) =
            self.tables.get(TypeId::of::<P>()).and_then(|table| table.downcast_ref::<Mods<L, S, P>>())
        {
            for run in mods {
                run(self, &mut scope.parent, &mut scope.children, mods.len());
            }
        }
        scope
    }
}

/// A mod given as a trait impl on its child type. It has no captures, so the registry can store a
/// plain function pointer for it.
pub trait Attach<P>: Sized + 'static {
    fn attach(lab: &FnLab, parent: &mut P) -> Self;
}

/// [`Lab`] with [`Identity`] lookup and [`Chain`] storage, except that a mod is a function pointer.
#[derive(Default)]
pub struct FnLab {
    tables: Identity,
}

type FnMod<P> = fn(&FnLab, &mut P, &mut Chain);

struct FnMods<P>(Vec<FnMod<P>>);

impl FnLab {
    pub fn add<P: 'static, C: Attach<P>>(&mut self) {
        fn run<P, C: Attach<P>>(lab: &FnLab, parent: &mut P, children: &mut Chain) {
            let child = C::attach(lab, parent);
            if kept::<C>() {
                children.push(child, 0);
            }
        }
        let table = self.tables.table_mut(TypeId::of::<P>(), || Box::new(FnMods::<P>(Vec::new())));
        table.downcast_mut::<FnMods<P>>().expect("table of P").0.push(run::<P, C>);
    }

    pub fn create<P: 'static>(&self, parent: P) -> Scope<P, Chain> {
        let mut scope = Scope { children: Chain::default(), parent };
        if let Some(FnMods(mods)) =
            self.tables.get(TypeId::of::<P>()).and_then(|table| table.downcast_ref::<FnMods<P>>())
        {
            for run in mods {
                run(self, &mut scope.parent, &mut scope.children);
            }
        }
        scope
    }
}
