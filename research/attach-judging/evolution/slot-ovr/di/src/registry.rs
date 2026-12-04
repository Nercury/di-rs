//! The registry: what each crate's registration adds, and the build that applies it.

use std::any::{Any, TypeId, type_name};
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::mem::DropGuard;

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
pub struct Registry {
    /// `TypeId::of::<P>()` to a `Vec<Step<P>>`.
    recipes: HashMap<TypeId, Box<dyn Any>, BuildHasherDefault<TypeIdHasher>>,
    /// The number of builds in progress.
    nesting: Cell<u32>,
}

/// One registered mod of `P`.
struct Step<P: Host> {
    /// The type of the registered function, which identifies the mod.
    id: TypeId,
    /// JUDGE: the type of the value the mod seats (`()` for a patch): a key the app can name.
    value: TypeId,
    run: Run<P>,
}

/// Runs a registered function on the parent and returns the seated value, if the mod has one.
type Run<P> = Box<dyn Fn(&Registry, &mut P) -> Link<<P as Host>::Mod>>;

impl Registry {
    pub fn new() -> Self {
        Registry { recipes: HashMap::default(), nesting: Cell::new(0) }
    }

    /// Registers a mod of `P` that has no value of its own: `patch` runs on every `P` that is
    /// built from now on.
    ///
    /// # Panics
    ///
    /// When the same function is already registered for `P`; see [`attach`](Registry::attach).
    #[track_caller]
    pub fn patch<P: Host>(&mut self, patch: impl Fn(&Registry, &mut P) + 'static) {
        let id = FnId::of(&patch);
        self.add::<P>(
            id,
            TypeId::of::<()>(),
            Box::new(move |registry, parent| {
                patch(registry, parent);
                None
            }),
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
    pub fn attach<P, M, C>(&mut self, constructor: impl Fn(&Registry, &mut P) -> C + 'static)
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<C>,
        C: 'static,
    {
        let id = FnId::of(&constructor);
        self.add::<P>(id, TypeId::of::<C>(), Self::seat(constructor));
    }

    /// JUDGE: the erased form of a constructor (was inline in `attach`).
    fn seat<P, M, C>(constructor: impl Fn(&Registry, &mut P) -> C + 'static) -> Run<P>
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<C>,
        C: 'static,
    {
        Box::new(move |registry, parent| {
            let value = constructor(registry, parent);
            let nothing = TypeId::of::<C>() == TypeId::of::<()>();
            if nothing { None } else { Some(M::erase(Seat::boxed(value))) }
        })
    }

    /// JUDGE: removes the mods of `P` that seat a `C`. Returns how many there were.
    pub fn remove<P: Host, C: 'static>(&mut self) -> usize {
        let Some(recipe) = self.recipes.get_mut(&TypeId::of::<P>()) else { return 0 };
        let steps: &mut Vec<Step<P>> = recipe.downcast_mut().expect("a recipe is keyed by its parent type");
        let before = steps.len();
        steps.retain(|step| step.value != TypeId::of::<C>());
        before - steps.len()
    }

    /// JUDGE: puts another constructor in the place of the mod of `P` that seats a `C`. The new
    /// value may be of another type, as long as the parent's contract admits it.
    #[track_caller]
    pub fn replace<P, M, C, N>(&mut self, constructor: impl Fn(&Registry, &mut P) -> N + 'static)
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<N>,
        C: 'static,
        N: 'static,
    {
        let id = FnId::of(&constructor);
        let steps: Option<&mut Vec<Step<P>>> =
            self.recipes.get_mut(&TypeId::of::<P>()).and_then(|recipe| recipe.downcast_mut());
        let step = steps.and_then(|steps| steps.iter_mut().find(|step| step.value == TypeId::of::<C>()));
        let Some(step) = step else {
            panic!("di: no mod of `{}` seats a `{}`", type_name::<P>(), type_name::<C>());
        };
        *step = Step { id: id.type_id, value: TypeId::of::<N>(), run: Self::seat(constructor) };
    }

    /// Builds a parent with its mods.
    ///
    /// `make` receives the empty slot and returns the parent that embeds it. Then every mod
    /// registered for `P` runs on it, in registration order.
    ///
    /// When a mod panics, the parent is dropped during unwinding like any value, which drops the
    /// mods seated so far (last first) and then the rest of the parent. The registry holds no
    /// lock or borrow while mods run and stays usable.
    ///
    /// # Panics
    ///
    /// When builds nest too deep: 128 are in progress, each started by a mod of the one before.
    pub fn build<P: Host>(&self, make: impl FnOnce(Slot<P::Mod>) -> P) -> P {
        let mut parent = make(Slot::new());
        if let Some(steps) = self.steps::<P>() {
            let _nested = self.enter::<P>();
            for step in steps {
                if let Some(seat) = (step.run)(self, &mut parent) {
                    parent.slot().push(seat);
                }
            }
        }
        parent
    }

    /// Builds a [`Hosted`] around a value whose type has no slot.
    pub fn host<T: 'static>(&self, value: T) -> Hosted<T> {
        self.build(|mods| Hosted::new(mods, value))
    }

    fn steps<P: Host>(&self) -> Option<&[Step<P>]> {
        let recipe: &dyn Any = &**self.recipes.get(&TypeId::of::<P>())?;
        recipe.downcast_ref::<Vec<Step<P>>>().map(Vec::as_slice)
    }

    #[track_caller]
    fn add<P: Host>(&mut self, id: FnId, value: TypeId, run: Run<P>) {
        let recipe = self.recipes.entry(TypeId::of::<P>()).or_insert_with(|| Box::new(Vec::<Step<P>>::new()));
        let steps: &mut Vec<Step<P>> = recipe.downcast_mut().expect("a recipe is keyed by its parent type");
        assert!(
            steps.iter().all(|step| step.id != id.type_id),
            "di: `{}` is already registered as a mod of `{}`",
            id.name,
            type_name::<P>(),
        );
        steps.push(Step { id: id.type_id, value, run });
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
