p = 'di/src/registry.rs'
s = open(p, encoding='utf-8').read()

def swap(old, new, count=1):
    global s
    assert s.count(old) >= 1, old
    s = s.replace(old, new, count)

swap('''use std::mem::DropGuard;
''', '''use std::marker::PhantomData;
use std::mem::DropGuard;
use std::pin::Pin;
''')

swap('''pub struct Registry {
    /// `TypeId::of::<P>()` to a `Vec<Step<P>>`.
    recipes: HashMap<TypeId, Box<dyn Any>, BuildHasherDefault<TypeIdHasher>>,
    /// The number of builds in progress.
    nesting: Cell<u32>,
}

/// One registered mod of `P`.
struct Step<P: Host> {
    /// The type of the registered function, which identifies the mod.
    id: TypeId,
    run: Run<P>,
}

/// Runs a registered function on the parent and returns the seated value, if the mod has one.
type Run<P> = Box<dyn Fn(&Registry, &mut P) -> Link<<P as Host>::Mod>>;

impl Registry {
    pub fn new() -> Self {
        Registry { recipes: HashMap::default(), nesting: Cell::new(0) }
    }
''', '''pub struct Registry<X = !> {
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
''')

swap('''    pub fn patch<P: Host>(&mut self, patch: impl Fn(&Registry, &mut P) + 'static) {
        let id = FnId::of(&patch);
        self.add::<P>(
            id,
            Box::new(move |registry, parent| {
                patch(registry, parent);
                None
            }),
        );''', '''    pub fn patch<P: Host>(&mut self, patch: impl Fn(&Registry<X>, &mut P) + 'static) {
        let id = FnId::of(&patch);
        self.add::<P>(
            id,
            Run::Sync(Box::new(move |registry, parent| {
                patch(registry, parent);
                Ok(None)
            })),
        );''')

swap('''    pub fn attach<P, M, C>(&mut self, constructor: impl Fn(&Registry, &mut P) -> C + 'static)''',
     '''    pub fn attach<P, M, C>(&mut self, constructor: impl Fn(&Registry<X>, &mut P) -> C + 'static)''')
swap('''        self.add::<P>(
            id,
            Box::new(move |registry, parent| {
                let value = constructor(registry, parent);
                // An erased slot admits `()` like any other type; a seat for it would be an
                // allocation that holds nothing.
                let nothing = TypeId::of::<C>() == TypeId::of::<()>();
                if nothing { None } else { Some(M::erase(Seat::boxed(value))) }
            }),
        );''', '''        self.add::<P>(id, Run::Sync(Box::new(move |registry, parent| Ok(seat::<M, C>(constructor(registry, parent))))));''')

# remove the old build and host (now on Registry<!>)
start = s.index('''    /// Builds a parent with its mods.
    ///
    /// `make` receives the empty slot''')
end = s.index('''    fn steps<P: Host>(&self)''')
s = s[:start] + s[end:]

swap('''    fn steps<P: Host>(&self) -> Option<&[Step<P>]> {
        let recipe: &dyn Any = &**self.recipes.get(&TypeId::of::<P>())?;
        recipe.downcast_ref::<Vec<Step<P>>>().map(Vec::as_slice)
    }''', '''    fn steps<P: Host>(&self) -> Option<&[Step<P, X>]> {
        let recipe: &dyn Any = &**self.recipes.get(&TypeId::of::<P>())?;
        recipe.downcast_ref::<Vec<Step<P, X>>>().map(Vec::as_slice)
    }''')
swap('''    fn add<P: Host>(&mut self, id: FnId, run: Run<P>) {
        let recipe = self.recipes.entry(TypeId::of::<P>()).or_insert_with(|| Box::new(Vec::<Step<P>>::new()));
        let steps: &mut Vec<Step<P>> = recipe.downcast_mut().expect("a recipe is keyed by its parent type");''',
     '''    fn add<P: Host>(&mut self, id: FnId, run: Run<P, X>) {
        let recipe = self.recipes.entry(TypeId::of::<P>()).or_insert_with(|| Box::new(Vec::<Step<P, X>>::new()));
        let steps: &mut Vec<Step<P, X>> = recipe.downcast_mut().expect("a recipe is keyed by its parent type");''')
open(p, 'w', encoding='utf-8', newline='\n').write(s)
print('patched')
