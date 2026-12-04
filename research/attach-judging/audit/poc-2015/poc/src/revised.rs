//! Contrast for check 6: the PoC with two changes that safe Rust allows directly.
//!
//! 1. Constructors get `&mut P` instead of `&P`, so a feature can register itself into its parent
//!    while it is constructed (a route into a router, a listener into a bus) without interior
//!    mutability in the parent type.
//! 2. Children drop before their parent, and later children before earlier ones, i.e. in reverse
//!    construction order. The PoC declares `obj` before `childs`, and struct fields drop in
//!    declaration order, so there the parent drops first and siblings drop first-to-last.
//!
//! Everything else (type-erased `Box<dyn Any>` children, `'static` bounds) is as in `original`.
//! The file uses only std, so compile-check fixtures can include it with `#[path]`.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::collections::hash_map::Entry;

type AnyConstructor = Box<dyn Fn(&Dependencies, &mut dyn Any) -> Box<dyn Any>>;

pub struct Scope<T> {
    // Declared before `obj` so it is dropped before `obj`. Never read: it is held only to be dropped.
    #[allow(dead_code)]
    childs: Children,
    pub obj: T,
}

/// Drops the children last-to-first.
struct Children(Vec<Box<dyn Any>>);

impl Drop for Children {
    fn drop(&mut self) {
        while let Some(child) = self.0.pop() {
            drop(child);
        }
    }
}

pub trait WithAll<T> {
    fn with_all(self, deps: &Dependencies) -> Scope<T>;
}

impl<T: Any> WithAll<T> for T {
    fn with_all(self, deps: &Dependencies) -> Scope<T> {
        deps.create_dependencies(self)
    }
}

pub struct Dependencies {
    constructors: HashMap<TypeId, Vec<AnyConstructor>>,
}

impl Dependencies {
    pub fn new() -> Dependencies {
        Dependencies { constructors: HashMap::new() }
    }

    pub fn create_dependencies<P: Any>(&self, mut obj: P) -> Scope<P> {
        let childs = match self.constructors.get(&TypeId::of::<P>()) {
            Some(list) => list.iter().map(|any_constructor| any_constructor(self, &mut obj)).collect(),
            None => vec![],
        };
        Scope { childs: Children(childs), obj }
    }

    pub fn on_one<P, C, F>(&mut self, constructor: F)
    where
        P: 'static + Any,
        C: 'static + Any,
        F: for<'r> Fn(&'r Dependencies, &mut P) -> C + 'static,
    {
        let any_constructor: AnyConstructor = Box::new(move |deps: &Dependencies, parent: &mut dyn Any| -> Box<dyn Any> {
            let concrete_parent = parent.downcast_mut::<P>().unwrap();
            Box::new(constructor(deps, concrete_parent))
        });
        match self.constructors.entry(TypeId::of::<P>()) {
            Entry::Occupied(mut list) => list.get_mut().push(any_constructor),
            Entry::Vacant(e) => {
                e.insert(vec![any_constructor]);
            }
        }
    }
}
