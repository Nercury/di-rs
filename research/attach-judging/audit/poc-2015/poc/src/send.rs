//! Thread-safe variant of the PoC: the `original` module plus marker bounds, still without `unsafe`.
//!
//! Changes against `original`:
//! - constructors are stored as `dyn Fn(..) + Send + Sync`, so the registry can move to another
//!   thread (`Send`) and be called through a shared reference from many threads at once (`Sync`);
//! - children are stored as `Box<dyn Any + Send>`, so a scope can move to another thread whenever its
//!   object can;
//! - `on_one` requires `F: Send + Sync` and `C: Send`, which is what building those boxes needs;
//! - `into_parts` hands the children to the `sync_via_*` wrappers of check 4.
//!
//! Parents get no marker bound: a parent never leaves the thread that calls `create_dependencies`
//! (constructors only borrow it), and `Scope<P>` gets `Send` from `P` by the auto-trait rules.
//! The file uses only std, so compile-check fixtures can include it with `#[path]`.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::collections::hash_map::Entry;

type AnyConstructor = Box<dyn Fn(&Dependencies, &dyn Any) -> Box<dyn Any + Send> + Send + Sync>;

#[derive(Debug)]
pub struct Scope<T> {
    pub obj: T,
    childs: Vec<Box<dyn Any + Send>>,
}

impl<T> Scope<T> {
    pub fn child_count(&self) -> usize {
        self.childs.len()
    }

    pub fn into_parts(self) -> (T, Vec<Box<dyn Any + Send>>) {
        (self.obj, self.childs)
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

    pub fn create_dependencies<P: Any>(&self, obj: P) -> Scope<P> {
        match self.constructors.get(&TypeId::of::<P>()) {
            Some(list) => {
                let childs: Vec<_> = list.iter().map(|any_constructor| any_constructor(self, &obj)).collect();
                Scope { obj, childs }
            }
            None => Scope { obj, childs: vec![] },
        }
    }

    pub fn on_one<P, C, F>(&mut self, constructor: F)
    where
        P: 'static + Any,
        C: 'static + Any + Send,
        F: for<'r> Fn(&'r Dependencies, &P) -> C + 'static + Send + Sync,
    {
        let any_constructor: AnyConstructor = Box::new(move |deps: &Dependencies, parent: &dyn Any| -> Box<dyn Any + Send> {
            let concrete_parent = parent.downcast_ref::<P>().unwrap();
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
