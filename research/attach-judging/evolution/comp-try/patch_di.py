p = 'di/src/lib.rs'
s = open(p, encoding='utf-8').read()

def swap(old, new, count=1):
    global s
    assert s.count(old) >= 1, old
    s = s.replace(old, new, count)

# Constructors mention the registry type, which gets the error parameter.
swap('''type Patch<P> = Box<dyn Fn(&Registry, &mut P)>;
type Constructor<P> = Box<dyn Fn(&Registry, &mut P) -> Slot>;

enum Mod<P> {
    Patch(Patch<P>),
    Attach(Constructor<P>),
}

/// Everything registered for one parent type.
struct Plan<P> {
    /// Patches and component constructors, in registration order.
    mods: Vec<Mod<P>>,
    /// The component type of each slot. The n-th `Mod::Attach` fills slot n.
    slots: Vec<TypeId>,
    /// Per event type `E` that has hooks, a `Vec<Hook<P, E>>` in registration order.
    events: Vec<(TypeId, Box<dyn Any>)>,
}

impl<P: 'static> Plan<P> {''', '''type Patch<P, X> = Box<dyn Fn(&Registry<X>, &mut P)>;
type Constructor<P, X> = Box<dyn Fn(&Registry<X>, &mut P) -> Result<Slot, X>>; // JUDGE: Result

enum Mod<P, X> {
    Patch(Patch<P, X>),
    Attach(Constructor<P, X>),
}

/// Everything registered for one parent type.
/// JUDGE: split in two. A scope keeps a pointer to the plan for dispatch; if the constructors
/// stayed in that struct, `Scope<P>` would need the registry's error parameter too.
struct Plan<P, X> {
    /// Patches and component constructors, in registration order.
    mods: Vec<Mod<P, X>>,
    dispatch: Rc<Dispatch<P>>,
}

/// JUDGE: the part of a plan that a scope holds.
struct Dispatch<P> {
    /// The component type of each slot. The n-th `Mod::Attach` fills slot n.
    slots: Vec<TypeId>,
    /// Per event type `E` that has hooks, a `Vec<Hook<P, E>>` in registration order.
    events: Vec<(TypeId, Box<dyn Any>)>,
}

impl<P: 'static> Dispatch<P> {''')

swap('''#[derive(Default)]
pub struct Registry {
    /// `Rc<Plan<P>>` under `TypeId::of::<P>()`. Each scope of `P` holds a clone for dispatch.
    plans: HashMap<TypeId, Rc<dyn Any>, BuildHasherDefault<TypeIdHasher>>,
    /// Number of `create` calls currently running constructors.
    depth: Cell<u32>,
}

impl Registry {
    pub fn new() -> Registry {
        Registry::default()
    }
''', '''pub struct Registry<X = !> {
    /// JUDGE: `Plan<P, X>` under `TypeId::of::<P>()`, boxed; the scope's share is inside it.
    plans: HashMap<TypeId, Box<dyn Any>, BuildHasherDefault<TypeIdHasher>>,
    /// Number of `create` calls currently running constructors.
    depth: Cell<u32>,
    error: PhantomData<fn() -> X>,
}

impl Default for Registry {
    fn default() -> Registry {
        Registry::new()
    }
}

impl Registry {
    pub fn new() -> Registry {
        Registry::fallible()
    }

    /// Unchanged for its callers.
    pub fn create<P: 'static>(&self, parent: P) -> Scope<P> {
        let Ok(scope) = self.try_create(parent);
        scope
    }
}

impl<X: 'static> Registry<X> {
    // JUDGE
    pub fn fallible() -> Registry<X> {
        Registry { plans: HashMap::default(), depth: Cell::new(0), error: PhantomData }
    }

    // JUDGE: a component constructor that may fail with its own error type.
    #[track_caller]
    pub fn try_attach<P: 'static, C: 'static, Y>(
        &mut self,
        constructor: impl Fn(&Registry<X>, &mut P) -> Result<C, Y> + 'static,
    ) -> Attached<'_, P, C>
    where
        X: From<Y>,
    {
        let plan = self.plan_mut::<P>();
        let dispatch = Rc::get_mut(&mut plan.dispatch).expect("checked by plan_mut");
        let component = TypeId::of::<C>();
        if dispatch.slots.contains(&component) {
            panic!("di: `{}` is already attached to `{}`", type_name::<C>(), type_name::<P>());
        }
        let slot = dispatch.slots.len();
        dispatch.slots.push(component);
        plan.mods.push(Mod::Attach(Box::new(move |registry, parent| Ok(Box::new(constructor(registry, parent)?)))));
        Attached { plan: dispatch, slot, component: PhantomData }
    }
''')

swap('''    pub fn patch<P: 'static>(&mut self, patch: impl Fn(&Registry, &mut P) + 'static) {''',
     '''    pub fn patch<P: 'static>(&mut self, patch: impl Fn(&Registry<X>, &mut P) + 'static) {''')

swap('''        constructor: impl Fn(&Registry, &mut P) -> C + 'static,
    ) -> Attached<'_, P, C> {
        let plan = self.plan_mut::<P>();
        let component = TypeId::of::<C>();
        if plan.slots.contains(&component) {
            panic!("di: `{}` is already attached to `{}`", type_name::<C>(), type_name::<P>());
        }
        let slot = plan.slots.len();
        plan.slots.push(component);
        plan.mods.push(Mod::Attach(Box::new(move |registry, parent| Box::new(constructor(registry, parent)))));
        Attached { plan, slot, component: PhantomData }
    }''', '''        constructor: impl Fn(&Registry<X>, &mut P) -> C + 'static,
    ) -> Attached<'_, P, C> {
        let plan = self.plan_mut::<P>();
        let dispatch = Rc::get_mut(&mut plan.dispatch).expect("checked by plan_mut");
        let component = TypeId::of::<C>();
        if dispatch.slots.contains(&component) {
            panic!("di: `{}` is already attached to `{}`", type_name::<C>(), type_name::<P>());
        }
        let slot = dispatch.slots.len();
        dispatch.slots.push(component);
        plan.mods.push(Mod::Attach(Box::new(move |registry, parent| Ok(Box::new(constructor(registry, parent))))));
        Attached { plan: dispatch, slot, component: PhantomData }
    }''')

swap('''        self.plan_mut::<P>().hooks_mut::<E>().push(Hook::Scope(Box::new(hook)));''',
     '''        let plan = self.plan_mut::<P>();
        Rc::get_mut(&mut plan.dispatch).expect("checked by plan_mut").hooks_mut::<E>().push(Hook::Scope(Box::new(hook)));''')

start = s.index('''    pub fn create<P: 'static>(&self, parent: P) -> Scope<P> {
        match self.plans.get(&TypeId::of::<P>()) {''')
end = s.index('''/// The component mod that [`Registry::attach`] just registered''')
s = s[:start] + '''    // JUDGE: was `create`.
    pub fn try_create<P: 'static>(&self, parent: P) -> Result<Scope<P>, X> {
        match self.plans.get(&TypeId::of::<P>()) {
            None => Ok(Scope { children: Children::None, plan: None, parent }),
            Some(plan) => self.build(plan, parent),
        }
    }

    #[inline(never)]
    fn build<P: 'static>(&self, plan: &Box<dyn Any>, mut parent: P) -> Result<Scope<P>, X> {
        let plan = plan.downcast_ref::<Plan<P, X>>().unwrap_or_else(|| unreachable!("a plan is stored under its parent type"));
        let dispatch = Rc::clone(&plan.dispatch);

        let depth = self.depth.get();
        if depth == MAX_DEPTH {
            panic!(
                "di: creating `{}` nests {MAX_DEPTH} creates deep; a mod constructor creates its own parent type without end",
                type_name::<P>()
            );
        }
        self.depth.set(depth + 1);
        let _restore_depth = DropGuard::new(&self.depth, |cell| cell.set(depth));

        // If a mod panics or fails, locals drop in reverse declaration order and arguments after
        // them: `children` (last built first), then `parent`.
        let mut children = Children::with_capacity(dispatch.slots.len());
        for registered in &plan.mods {
            match registered {
                Mod::Patch(patch) => patch(self, &mut parent),
                Mod::Attach(constructor) => children.push(constructor(self, &mut parent)?),
            }
        }
        Ok(Scope { children, plan: Some(dispatch), parent })
    }

    #[track_caller]
    fn plan_mut<P: 'static>(&mut self) -> &mut Plan<P, X> {
        let plan = self.plans.entry(TypeId::of::<P>()).or_insert_with(|| {
            Box::new(Plan::<P, X> { mods: Vec::new(), dispatch: Rc::new(Dispatch { slots: Vec::new(), events: Vec::new() }) })
        });
        let plan: &mut Plan<P, X> = plan.downcast_mut().expect("a plan is stored under its parent type");
        if Rc::get_mut(&mut plan.dispatch).is_none() {
            panic!("di: cannot register a mod of `{}` while one of its scopes is alive", type_name::<P>());
        }
        plan
    }
}

''' + s[end:]

swap('''pub struct Attached<'r, P, C> {
    plan: &'r mut Plan<P>,''', '''pub struct Attached<'r, P, C> {
    plan: &'r mut Dispatch<P>,''')
swap('''    plan: Option<Rc<Plan<P>>>,''', '''    plan: Option<Rc<Dispatch<P>>>,''')
open(p, 'w', encoding='utf-8', newline='\n').write(s)
print('patched')
