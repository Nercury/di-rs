//! JUDGE: the registry of attach-embedded-slot with a thread-mode parameter. `Registry<Local>` is
//! the registry as built (any `'static` function); `Registry<Shared>` stores `Send + Sync`
//! functions and is `Send + Sync` itself. Whether what it builds can cross threads is not the
//! registry's business in this design: that is the parent's contract (`trait Job: Any + Send`).
//!
//! Changes against di/src/registry.rs: the mode trait and its two impls; `attach`/`patch` exist
//! for `Local` without bounds and as `attach_send`/`patch_send` for every mode; the nesting
//! counter moved from a `Cell` in the registry to a thread-local, so the registry has no interior
//! mutability and the constructor signature (`&Registry`) stays.

use std::any::{Any, TypeId, type_name};
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::mem::DropGuard;

use crate::slot::Link;
use crate::{Admits, Host, Hosted, Seat, Slot};

const MAX_NESTING: u32 = 128;

thread_local! {
    /// The number of builds in progress on this thread.
    static NESTING: Cell<u32> = const { Cell::new(0) };
}

pub struct Local;
pub struct Shared;

pub trait Mode: Sized + 'static {
    /// An erased `Vec<Step<P, Self>>`.
    type Recipe: ?Sized + 'static;
    /// An erased registered function.
    type Run<P: Host>: ?Sized + 'static;

    fn new_recipe<P: Host>() -> Box<Self::Recipe>;
    fn recipe_any(recipe: &Self::Recipe) -> &dyn Any;
    fn recipe_any_mut(recipe: &mut Self::Recipe) -> &mut dyn Any;
    fn call<P: Host>(run: &Self::Run<P>, registry: &Registry<Self>, parent: &mut P) -> Link<P::Mod>;
    /// What every mode accepts.
    fn run_send<P: Host>(
        run: impl Fn(&Registry<Self>, &mut P) -> Link<P::Mod> + Send + Sync + 'static,
    ) -> Box<Self::Run<P>>;
}

impl Mode for Local {
    type Recipe = dyn Any;
    type Run<P: Host> = dyn Fn(&Registry<Local>, &mut P) -> Link<P::Mod>;

    fn new_recipe<P: Host>() -> Box<dyn Any> {
        Box::new(Vec::<Step<P, Local>>::new())
    }
    fn recipe_any(recipe: &dyn Any) -> &dyn Any {
        recipe
    }
    fn recipe_any_mut(recipe: &mut dyn Any) -> &mut dyn Any {
        recipe
    }
    fn call<P: Host>(run: &Self::Run<P>, registry: &Registry<Local>, parent: &mut P) -> Link<P::Mod> {
        run(registry, parent)
    }
    fn run_send<P: Host>(
        run: impl Fn(&Registry<Local>, &mut P) -> Link<P::Mod> + Send + Sync + 'static,
    ) -> Box<Self::Run<P>> {
        Box::new(run)
    }
}

impl Mode for Shared {
    type Recipe = dyn Any + Send + Sync;
    type Run<P: Host> = dyn Fn(&Registry<Shared>, &mut P) -> Link<P::Mod> + Send + Sync;

    fn new_recipe<P: Host>() -> Box<dyn Any + Send + Sync> {
        Box::new(Vec::<Step<P, Shared>>::new())
    }
    fn recipe_any(recipe: &(dyn Any + Send + Sync)) -> &dyn Any {
        recipe
    }
    fn recipe_any_mut(recipe: &mut (dyn Any + Send + Sync)) -> &mut dyn Any {
        recipe
    }
    fn call<P: Host>(run: &Self::Run<P>, registry: &Registry<Shared>, parent: &mut P) -> Link<P::Mod> {
        run(registry, parent)
    }
    fn run_send<P: Host>(
        run: impl Fn(&Registry<Shared>, &mut P) -> Link<P::Mod> + Send + Sync + 'static,
    ) -> Box<Self::Run<P>> {
        Box::new(run)
    }
}

pub struct Registry<T: Mode = Local> {
    recipes: HashMap<TypeId, Box<T::Recipe>, BuildHasherDefault<TypeIdHasher>>,
}

struct Step<P: Host, T: Mode> {
    id: TypeId,
    run: Box<T::Run<P>>,
}

impl<T: Mode> Registry<T> {
    pub fn new() -> Self {
        Registry { recipes: HashMap::default() }
    }

    /// Valid in every mode: a `Send + Sync` patch.
    #[track_caller]
    pub fn patch_send<P: Host>(&mut self, patch: impl Fn(&Registry<T>, &mut P) + Send + Sync + 'static) {
        let id = FnId::of(&patch);
        self.add::<P>(
            id,
            T::run_send(move |registry, parent: &mut P| {
                patch(registry, parent);
                None
            }),
        );
    }

    /// Valid in every mode: a `Send + Sync` constructor. Whether its value has to be `Send` is
    /// decided by the parent's contract `M`, through `Admits`.
    #[track_caller]
    pub fn attach_send<P, M, C>(&mut self, constructor: impl Fn(&Registry<T>, &mut P) -> C + Send + Sync + 'static)
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<C>,
        C: 'static,
    {
        let id = FnId::of(&constructor);
        self.add::<P>(
            id,
            T::run_send(move |registry, parent: &mut P| {
                let value = constructor(registry, parent);
                let nothing = TypeId::of::<C>() == TypeId::of::<()>();
                if nothing { None } else { Some(M::erase(Seat::boxed(value))) }
            }),
        );
    }

    pub fn build<P: Host>(&self, make: impl FnOnce(Slot<P::Mod>) -> P) -> P {
        let mut parent = make(Slot::new());
        if let Some(steps) = self.steps::<P>() {
            let _nested = enter::<P>();
            for step in steps {
                if let Some(seat) = T::call(&step.run, self, &mut parent) {
                    parent.slot().push(seat);
                }
            }
        }
        parent
    }

    pub fn host<V: 'static>(&self, value: V) -> Hosted<V> {
        self.build(|mods| Hosted::new(mods, value))
    }

    fn steps<P: Host>(&self) -> Option<&[Step<P, T>]> {
        let recipe = T::recipe_any(self.recipes.get(&TypeId::of::<P>())?);
        recipe.downcast_ref::<Vec<Step<P, T>>>().map(Vec::as_slice)
    }

    #[track_caller]
    fn add<P: Host>(&mut self, id: FnId, run: Box<T::Run<P>>) {
        let recipe = self.recipes.entry(TypeId::of::<P>()).or_insert_with(T::new_recipe::<P>);
        let steps: &mut Vec<Step<P, T>> =
            T::recipe_any_mut(recipe).downcast_mut().expect("a recipe is keyed by its parent type");
        assert!(
            steps.iter().all(|step| step.id != id.type_id),
            "di: `{}` is already registered as a mod of `{}`",
            id.name,
            type_name::<P>(),
        );
        steps.push(Step { id: id.type_id, run });
    }
}

/// The single-threaded registrations, without bounds, as built.
impl Registry<Local> {
    #[track_caller]
    pub fn patch<P: Host>(&mut self, patch: impl Fn(&Registry, &mut P) + 'static) {
        let id = FnId::of(&patch);
        self.add::<P>(
            id,
            Box::new(move |registry, parent| {
                patch(registry, parent);
                None
            }),
        );
    }

    #[track_caller]
    pub fn attach<P, M, C>(&mut self, constructor: impl Fn(&Registry, &mut P) -> C + 'static)
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<C>,
        C: 'static,
    {
        let id = FnId::of(&constructor);
        self.add::<P>(
            id,
            Box::new(move |registry, parent| {
                let value = constructor(registry, parent);
                let nothing = TypeId::of::<C>() == TypeId::of::<()>();
                if nothing { None } else { Some(M::erase(Seat::boxed(value))) }
            }),
        );
    }
}

/// Counts a build in progress on this thread until the returned guard is dropped.
fn enter<P>() -> impl Drop {
    let nesting = NESTING.get();
    assert!(
        nesting < MAX_NESTING,
        "di: {MAX_NESTING} builds are nested inside each other's mod constructors, the innermost of `{}`",
        type_name::<P>(),
    );
    NESTING.set(nesting + 1);
    DropGuard::new((), |()| NESTING.set(NESTING.get() - 1))
}

impl<T: Mode> Default for Registry<T> {
    fn default() -> Self {
        Registry::new()
    }
}

struct FnId {
    type_id: TypeId,
    name: &'static str,
}

impl FnId {
    fn of<F: 'static>(_: &F) -> Self {
        FnId { type_id: TypeId::of::<F>(), name: type_name::<F>() }
    }
}

#[derive(Default)]
struct TypeIdHasher(u64);

impl Hasher for TypeIdHasher {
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
