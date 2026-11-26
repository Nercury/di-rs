//! The 2015 proof of concept from GitHub issue #1, ported to edition 2024.
//!
//! The edits are exactly the ones edition 2021+ requires: `dyn` in front of each of the 12 trait
//! object types, on 5 lines (bare `Box<Any>`, `Box<Fn(..)>`, `&Any` are error E0782 there; see the
//! `check1_verbatim_2015.rs` compile check). `fn main` moved to the `check1-port` binary so the
//! other checks can use these types. Formatting is left as in the issue.

use std::any::{ Any, TypeId };
use std::collections::HashMap;
use std::collections::hash_map::Entry;

#[derive(Debug)]
pub struct Scope<T> {
    pub obj: T,
    childs: Vec<Box<dyn Any>>,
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
    constructors: HashMap<TypeId, Vec<Box<dyn Fn(&Dependencies, &dyn Any) -> Box<dyn Any>>>>,
}

impl Dependencies {
    pub fn new() -> Dependencies {
        Dependencies {
            constructors: HashMap::new()
        }
    }

    pub fn create_dependencies<P: Any>(&self, obj: P) -> Scope<P> {
        match self.constructors.get(&TypeId::of::<P>()) {
            Some(list) => {
                let dependencies: Vec<_> = list.iter()
                    .map(|any_constructor| any_constructor(&self, &obj))
                    .collect();

                Scope { obj: obj, childs: dependencies }
            },
            None => Scope { obj: obj, childs: vec![] },
        }
    }

    pub fn on_one<P, C, F>(&mut self, constructor: F)
        where
            P: 'static + Any, C: 'static + Any,
            F: for<'r> Fn(&'r Dependencies, &P) -> C + 'static
    {
        self.upsert(TypeId::of::<P>(), any_constructor(constructor));
    }

    fn upsert(
        &mut self,
        type_id: TypeId,
        any_constructor: Box<dyn Fn(&Dependencies, &dyn Any) -> Box<dyn Any>>
    ) {
        match self.constructors.entry(type_id) {
            Entry::Occupied(mut list) => {
                list.get_mut().push(any_constructor);
            },
            Entry::Vacant(e) => {
                e.insert(vec![any_constructor]);
            },
        };
    }

}

fn any_constructor<P, C, F>(constructor: F) -> Box<dyn Fn(&Dependencies, &dyn Any) -> Box<dyn Any>>
    where F: for<'r> Fn(&'r Dependencies, &P) -> C + 'static, P: 'static + Any, C: 'static + Any
{
    Box::new(move |deps: &Dependencies, parent: &dyn Any| -> Box<dyn Any> {
        let concrete_parent = parent.downcast_ref::<P>().unwrap();
        let child = constructor(deps, concrete_parent);
        Box::new(child)
    })
}
