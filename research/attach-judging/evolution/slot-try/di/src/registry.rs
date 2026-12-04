//! The registry: what each crate's registration adds, and the build that applies it.

use std::any::{Any, TypeId, type_name};
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::marker::PhantomData;
use std::mem::DropGuard;
use std::pin::Pin;

use crate::slot::Link;
use crate::{Admits, Host, Hosted, Seat, Slot};

/// How many builds may be in progress at once, each started by a mod constructor of the one
/// before it. A mod of `X` that always builds another `X` reaches this instead of overflowing
/// the stack.
const MAX_NESTING: u32 = 128;

/// The mods of every parent type, in the order they were registered.
///
/// Each crate adds its mods in its own registration function, which the app calls. Registration
/// needs `&mut Registry`, building needs `&Registry`: a constructor can build other parents but
/// cannot register. A parent is built with the mods registered at that moment.
pub struct Registry<X = !> {
    /// `TypeId::of::<P>()` to a `Vec<Step<P, X>>`.
    recipes: HashMap<TypeId, Box<dyn Any>, BuildHasherDefault<TypeIdHasher>>,
    /// The number of builds in progress.
    nesting: Cell<u32>,
    error: PhantomData<fn() -> X>, // JUDGE
}

/// One registered mod of `P`.
struct Step<P: Host, X> {
    /// The type of the registered function, which identifies the mod.
    id: TypeId,
    run: Run<P, X>,
}

/// JUDGE: a sync step returns a Result; an async step is a second erased form.
enum Run<P: Host, X> {
    Sync(Box<dyn Fn(&Registry<X>, &mut P) -> Result<Link<<P as Host>::Mod>, X>>),
    Async(Box<dyn AsyncRun<P, X>>),
}

trait AsyncRun<P: Host, X> {
    fn run<'a>(
        &'a self,
        registry: &'a Registry<X>,
        parent: &'a mut P,
    ) -> Pin<Box<dyn Future<Output = Result<Link<P::Mod>, X>> + 'a>>;
}

struct AsyncCtor<F, C>(F, PhantomData<fn() -> C>);

impl<P, M, X, C, F> AsyncRun<P, X> for AsyncCtor<F, C>
where
    P: Host<Mod = M>,
    M: ?Sized + Admits<C>,
    C: 'static,
    F: for<'a> AsyncFn(&'a Registry<X>, &'a mut P) -> C,
{
    fn run<'a>(
        &'a self,
        registry: &'a Registry<X>,
        parent: &'a mut P,
    ) -> Pin<Box<dyn Future<Output = Result<Link<M>, X>> + 'a>> {
        Box::pin(async move { Ok(seat::<M, C>((self.0)(registry, parent).await)) })
    }
}

/// JUDGE: seats a value unless it is `()` (was inline in `attach`).
fn seat<M: ?Sized + Admits<C>, C: 'static>(value: C) -> Link<M> {
    let nothing = TypeId::of::<C>() == TypeId::of::<()>();
    if nothing { None } else { Some(M::erase(Seat::boxed(value))) }
}

impl Registry {
    pub fn new() -> Self {
        Registry::fallible()
    }

    /// Unchanged for its callers.
    pub fn build<P: Host>(&self, make: impl FnOnce(Slot<P::Mod>) -> P) -> P {
        let Ok(parent) = self.try_build(make);
        parent
    }

    /// Builds a [`Hosted`] around a value whose type has no slot.
    pub fn host<T: 'static>(&self, value: T) -> Hosted<T> {
        self.build(|mods| Hosted::new(mods, value))
    }
}

impl<X: 'static> Registry<X> {
    // JUDGE
    pub fn fallible() -> Self {
        Registry { recipes: HashMap::default(), nesting: Cell::new(0), error: PhantomData }
    }

    // JUDGE: a constructor that may fail with its own error type.
    #[track_caller]
    pub fn try_attach<P, M, C, Y>(&mut self, constructor: impl Fn(&Registry<X>, &mut P) -> Result<C, Y> + 'static)
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<C>,
        C: 'static,
        X: From<Y>,
    {
        let id = FnId::of(&constructor);
        self.add::<P>(id, Run::Sync(Box::new(move |registry, parent| Ok(seat::<M, C>(constructor(registry, parent)?)))));
    }

    // JUDGE: an async constructor: one boxed future per call.
    #[track_caller]
    pub fn attach_async<P, M, C, F>(&mut self, constructor: F)
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<C>,
        C: 'static,
        F: for<'a> AsyncFn(&'a Registry<X>, &'a mut P) -> C + 'static,
    {
        let id = FnId::of(&constructor);
        self.add::<P>(id, Run::Async(Box::new(AsyncCtor(constructor, PhantomData))));
    }

    // JUDGE: was `build`. On failure the parent is dropped, which drops the mods seated so far.
    pub fn try_build<P: Host>(&self, make: impl FnOnce(Slot<P::Mod>) -> P) -> Result<P, X> {
        let mut parent = make(Slot::new());
        if let Some(steps) = self.steps::<P>() {
            let _nested = self.enter::<P>();
            for step in steps {
                let Run::Sync(run) = &step.run else {
                    panic!("di: `{}` has an async mod; build it with `build_async`", type_name::<P>());
                };
                if let Some(seat) = run(self, &mut parent)? {
                    parent.slot().push(seat);
                }
            }
        }
        Ok(parent)
    }

    // JUDGE
    pub async fn build_async<P: Host>(&self, make: impl FnOnce(Slot<P::Mod>) -> P) -> Result<P, X> {
        let mut parent = make(Slot::new());
        if let Some(steps) = self.steps::<P>() {
            let _nested = self.enter::<P>();
            for step in steps {
                let seat = match &step.run {
                    Run::Sync(run) => run(self, &mut parent)?,
                    Run::Async(run) => run.run(self, &mut parent).await?,
                };
                if let Some(seat) = seat {
                    parent.slot().push(seat);
                }
            }
        }
        Ok(parent)
    }

    /// Registers a mod of `P` that has no value of its own: `patch` runs on every `P` that is
    /// built from now on.
    ///
    /// # Panics
    ///
    /// When the same function is already registered for `P`; see [`attach`](Registry::attach).
    #[track_caller]
    pub fn patch<P: Host>(&mut self, patch: impl Fn(&Registry<X>, &mut P) + 'static) {
        let id = FnId::of(&patch);
        self.add::<P>(
            id,
            Run::Sync(Box::new(move |registry, parent| {
                patch(registry, parent);
                Ok(None)
            })),
        );
    }

    /// Registers a mod of `P` that has a value: `constructor` runs on every `P` that is built
    /// from now on, may patch it, and returns the value that rides along in its slot.
    ///
    /// Mods run in registration order. The parent a constructor sees already carries the values
    /// of the mods registered before it. A constructor that returns `()` seats nothing.
    ///
    /// # Panics
    ///
    /// When the same function is already registered for `P`. A mod is identified by the type of
    /// its function: a function item or a closure expression. Running one crate's registration
    /// twice is therefore refused, and so are two closures made by one expression, and two
    /// function pointers of one signature.
    #[track_caller]
    pub fn attach<P, M, C>(&mut self, constructor: impl Fn(&Registry<X>, &mut P) -> C + 'static)
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<C>,
        C: 'static,
    {
        let id = FnId::of(&constructor);
        self.add::<P>(id, Run::Sync(Box::new(move |registry, parent| Ok(seat::<M, C>(constructor(registry, parent))))));
    }

    fn steps<P: Host>(&self) -> Option<&[Step<P, X>]> {
        let recipe: &dyn Any = &**self.recipes.get(&TypeId::of::<P>())?;
        recipe.downcast_ref::<Vec<Step<P, X>>>().map(Vec::as_slice)
    }

    #[track_caller]
    fn add<P: Host>(&mut self, id: FnId, run: Run<P, X>) {
        let recipe = self.recipes.entry(TypeId::of::<P>()).or_insert_with(|| Box::new(Vec::<Step<P, X>>::new()));
        let steps: &mut Vec<Step<P, X>> = recipe.downcast_mut().expect("a recipe is keyed by its parent type");
        assert!(
            steps.iter().all(|step| step.id != id.type_id),
            "di: `{}` is already registered as a mod of `{}`",
            id.name,
            type_name::<P>(),
        );
        steps.push(Step { id: id.type_id, run });
    }

    /// Counts a build in progress until the returned guard is dropped.
    fn enter<P>(&self) -> impl Drop + '_ {
        let nesting = self.nesting.get();
        assert!(
            nesting < MAX_NESTING,
            "di: {MAX_NESTING} builds are nested inside each other's mod constructors, the innermost of `{}`; \
             a mod that always builds its own parent type again never finishes",
            type_name::<P>(),
        );
        self.nesting.set(nesting + 1);
        DropGuard::new(&self.nesting, |nesting| nesting.set(nesting.get() - 1))
    }
}

impl Default for Registry {
    fn default() -> Self {
        Registry::new()
    }
}

/// The identity of a registered function: its type, and the type's name for messages.
struct FnId {
    type_id: TypeId,
    name: &'static str,
}

impl FnId {
    fn of<F: 'static>(_: &F) -> Self {
        FnId { type_id: TypeId::of::<F>(), name: type_name::<F>() }
    }
}

/// Hashes a `TypeId` to itself: a `TypeId` already is a hash and writes it as one `u64`.
#[derive(Default)]
struct TypeIdHasher(u64);

impl Hasher for TypeIdHasher {
    fn write_u64(&mut self, id: u64) {
        self.0 = id;
    }

    // `TypeId` does not call this today. It keeps the map correct should that change.
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
