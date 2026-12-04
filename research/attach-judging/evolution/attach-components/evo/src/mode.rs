//! Thread probe: attach-components with a thread-mode parameter, reduced to the parts that
//! differ per mode: component slots, constructors, per-slot hooks, and the pointer that a scope
//! holds to its type's plan (`Rc` or `Arc`, a GAT pointer family). Patches, `Registry::on`,
//! `Components` and the None/One/Many storage are left out: they add nothing mode-specific.
//!
//! The nesting counter (`Cell<u32>` in the registry of the real di) moves into a `Cx` that
//! constructors receive, as attach-lean-erased does, so that the registry has no interior
//! mutability.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::sync::Arc;

pub struct Local;
pub struct Shared;

pub struct HookEntry<M: Mode, P: 'static, E: 'static> {
    slot: usize,
    call: Box<M::Hook<P, E>>,
}

pub struct PlanData<M: Mode, P: 'static> {
    ctors: Vec<Box<M::Ctor<P>>>,
    slots: Vec<TypeId>,
    events: Vec<(TypeId, Box<M::HookList>)>,
}

pub trait Mode: Sized + 'static {
    type Slot: ?Sized + 'static;
    type Ctor<P: 'static>: ?Sized + 'static;
    type Hook<P: 'static, E: 'static>: ?Sized + 'static;
    type HookList: ?Sized + 'static;
    /// The pointer family: what a scope holds to its type's plan.
    type Plan<P: 'static>: Clone + Deref<Target = PlanData<Self, P>>;
    type ErasedPlan: 'static;

    fn slot_any(slot: &mut Self::Slot) -> &mut dyn Any;
    fn slot_ref(slot: &Self::Slot) -> &dyn Any;
    fn run_ctor<P: 'static>(ctor: &Self::Ctor<P>, cx: Cx<'_, Self>, parent: &mut P) -> Box<Self::Slot>;
    fn run_hook<P: 'static, E: 'static>(hook: &Self::Hook<P, E>, parent: &mut P, component: &mut dyn Any, event: &mut E);
    fn new_plan<P: 'static>() -> Self::ErasedPlan;
    fn share_plan<P: 'static>(erased: &Self::ErasedPlan) -> Self::Plan<P>;
    /// `None` while a scope holds the plan.
    fn plan_mut<P: 'static>(erased: &mut Self::ErasedPlan) -> Option<&mut PlanData<Self, P>>;
    fn new_hook_list<P: 'static, E: 'static>() -> Box<Self::HookList>;
    fn hook_list<P: 'static, E: 'static>(list: &Self::HookList) -> Option<&Vec<HookEntry<Self, P, E>>>;
    fn hook_list_mut<P: 'static, E: 'static>(list: &mut Self::HookList) -> Option<&mut Vec<HookEntry<Self, P, E>>>;

    // What every mode accepts, so that one registration function serves every mode.
    fn slot_send<C: Send + 'static>(component: C) -> Box<Self::Slot>;
    fn ctor_send<P: 'static>(
        ctor: impl Fn(Cx<'_, Self>, &mut P) -> Box<Self::Slot> + Send + Sync + 'static,
    ) -> Box<Self::Ctor<P>>;
    fn hook_send<P: 'static, E: 'static>(
        hook: impl Fn(&mut P, &mut dyn Any, &mut E) + Send + Sync + 'static,
    ) -> Box<Self::Hook<P, E>>;
}

impl Mode for Local {
    type Slot = dyn Any;
    type Ctor<P: 'static> = dyn Fn(Cx<'_, Local>, &mut P) -> Box<dyn Any>;
    type Hook<P: 'static, E: 'static> = dyn Fn(&mut P, &mut dyn Any, &mut E);
    type HookList = dyn Any;
    type Plan<P: 'static> = Rc<PlanData<Local, P>>;
    type ErasedPlan = Rc<dyn Any>;

    fn slot_any(slot: &mut dyn Any) -> &mut dyn Any {
        slot
    }
    fn slot_ref(slot: &dyn Any) -> &dyn Any {
        slot
    }
    fn run_ctor<P: 'static>(ctor: &Self::Ctor<P>, cx: Cx<'_, Local>, parent: &mut P) -> Box<dyn Any> {
        ctor(cx, parent)
    }
    fn run_hook<P: 'static, E: 'static>(hook: &Self::Hook<P, E>, parent: &mut P, component: &mut dyn Any, event: &mut E) {
        hook(parent, component, event)
    }
    fn new_plan<P: 'static>() -> Rc<dyn Any> {
        Rc::new(PlanData::<Local, P> { ctors: Vec::new(), slots: Vec::new(), events: Vec::new() })
    }
    fn share_plan<P: 'static>(erased: &Rc<dyn Any>) -> Rc<PlanData<Local, P>> {
        Rc::clone(erased).downcast().unwrap_or_else(|_| unreachable!())
    }
    fn plan_mut<P: 'static>(erased: &mut Rc<dyn Any>) -> Option<&mut PlanData<Local, P>> {
        Rc::get_mut(erased)?.downcast_mut()
    }
    fn new_hook_list<P: 'static, E: 'static>() -> Box<dyn Any> {
        Box::new(Vec::<HookEntry<Local, P, E>>::new())
    }
    fn hook_list<P: 'static, E: 'static>(list: &dyn Any) -> Option<&Vec<HookEntry<Local, P, E>>> {
        list.downcast_ref()
    }
    fn hook_list_mut<P: 'static, E: 'static>(list: &mut dyn Any) -> Option<&mut Vec<HookEntry<Local, P, E>>> {
        list.downcast_mut()
    }
    fn slot_send<C: Send + 'static>(component: C) -> Box<dyn Any> {
        Box::new(component)
    }
    fn ctor_send<P: 'static>(
        ctor: impl Fn(Cx<'_, Local>, &mut P) -> Box<dyn Any> + Send + Sync + 'static,
    ) -> Box<Self::Ctor<P>> {
        Box::new(ctor)
    }
    fn hook_send<P: 'static, E: 'static>(
        hook: impl Fn(&mut P, &mut dyn Any, &mut E) + Send + Sync + 'static,
    ) -> Box<Self::Hook<P, E>> {
        Box::new(hook)
    }
}

impl Mode for Shared {
    type Slot = dyn Any + Send;
    type Ctor<P: 'static> = dyn Fn(Cx<'_, Shared>, &mut P) -> Box<dyn Any + Send> + Send + Sync;
    type Hook<P: 'static, E: 'static> = dyn Fn(&mut P, &mut dyn Any, &mut E) + Send + Sync;
    type HookList = dyn Any + Send + Sync;
    type Plan<P: 'static> = Arc<PlanData<Shared, P>>;
    type ErasedPlan = Arc<dyn Any + Send + Sync>;

    fn slot_any(slot: &mut (dyn Any + Send)) -> &mut dyn Any {
        slot
    }
    fn slot_ref(slot: &(dyn Any + Send)) -> &dyn Any {
        slot
    }
    fn run_ctor<P: 'static>(ctor: &Self::Ctor<P>, cx: Cx<'_, Shared>, parent: &mut P) -> Box<dyn Any + Send> {
        ctor(cx, parent)
    }
    fn run_hook<P: 'static, E: 'static>(hook: &Self::Hook<P, E>, parent: &mut P, component: &mut dyn Any, event: &mut E) {
        hook(parent, component, event)
    }
    fn new_plan<P: 'static>() -> Arc<dyn Any + Send + Sync> {
        Arc::new(PlanData::<Shared, P> { ctors: Vec::new(), slots: Vec::new(), events: Vec::new() })
    }
    fn share_plan<P: 'static>(erased: &Arc<dyn Any + Send + Sync>) -> Arc<PlanData<Shared, P>> {
        Arc::clone(erased).downcast().unwrap_or_else(|_| unreachable!())
    }
    fn plan_mut<P: 'static>(erased: &mut Arc<dyn Any + Send + Sync>) -> Option<&mut PlanData<Shared, P>> {
        Arc::get_mut(erased)?.downcast_mut()
    }
    fn new_hook_list<P: 'static, E: 'static>() -> Box<dyn Any + Send + Sync> {
        Box::new(Vec::<HookEntry<Shared, P, E>>::new())
    }
    fn hook_list<P: 'static, E: 'static>(list: &(dyn Any + Send + Sync)) -> Option<&Vec<HookEntry<Shared, P, E>>> {
        list.downcast_ref()
    }
    fn hook_list_mut<P: 'static, E: 'static>(
        list: &mut (dyn Any + Send + Sync),
    ) -> Option<&mut Vec<HookEntry<Shared, P, E>>> {
        list.downcast_mut()
    }
    fn slot_send<C: Send + 'static>(component: C) -> Box<dyn Any + Send> {
        Box::new(component)
    }
    fn ctor_send<P: 'static>(
        ctor: impl Fn(Cx<'_, Shared>, &mut P) -> Box<dyn Any + Send> + Send + Sync + 'static,
    ) -> Box<Self::Ctor<P>> {
        Box::new(ctor)
    }
    fn hook_send<P: 'static, E: 'static>(
        hook: impl Fn(&mut P, &mut dyn Any, &mut E) + Send + Sync + 'static,
    ) -> Box<Self::Hook<P, E>> {
        Box::new(hook)
    }
}

pub struct Registry<M: Mode = Local> {
    plans: HashMap<TypeId, M::ErasedPlan>,
}

pub struct Cx<'r, M: Mode> {
    registry: &'r Registry<M>,
    depth: u32,
}

impl<M: Mode> Clone for Cx<'_, M> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<M: Mode> Copy for Cx<'_, M> {}

impl<M: Mode> Default for Registry<M> {
    fn default() -> Self {
        Registry { plans: HashMap::new() }
    }
}

impl<M: Mode> Registry<M> {
    pub fn new() -> Self {
        Self::default()
    }

    fn plan_mut<P: 'static>(&mut self) -> &mut PlanData<M, P> {
        let erased = self.plans.entry(TypeId::of::<P>()).or_insert_with(M::new_plan::<P>);
        M::plan_mut::<P>(erased).expect("di: cannot register while a scope of this type is alive")
    }

    /// Valid in every mode: a `Send + Sync` constructor of a `Send` component.
    pub fn attach_send<P: 'static, C: Send + 'static>(
        &mut self,
        constructor: impl Fn(Cx<'_, M>, &mut P) -> C + Send + Sync + 'static,
    ) -> Attached<'_, P, C, M> {
        let plan = self.plan_mut::<P>();
        let slot = plan.slots.len();
        plan.slots.push(TypeId::of::<C>());
        plan.ctors.push(M::ctor_send(move |cx, parent: &mut P| M::slot_send(constructor(cx, parent))));
        Attached { plan, slot, component: PhantomData }
    }

    pub fn cx(&self) -> Cx<'_, M> {
        Cx { registry: self, depth: 0 }
    }

    pub fn create<P: 'static>(&self, parent: P) -> Scope<P, M> {
        self.cx().create(parent)
    }
}

/// The single-threaded registration: no bounds on the constructor or the component.
impl Registry<Local> {
    pub fn attach<P: 'static, C: 'static>(
        &mut self,
        constructor: impl Fn(Cx<'_, Local>, &mut P) -> C + 'static,
    ) -> Attached<'_, P, C, Local> {
        let plan = self.plan_mut::<P>();
        let slot = plan.slots.len();
        plan.slots.push(TypeId::of::<C>());
        plan.ctors.push(Box::new(move |cx, parent: &mut P| Box::new(constructor(cx, parent))));
        Attached { plan, slot, component: PhantomData }
    }
}

impl<M: Mode> Cx<'_, M> {
    pub fn create<P: 'static>(self, mut parent: P) -> Scope<P, M> {
        let Some(erased) = self.registry.plans.get(&TypeId::of::<P>()) else {
            return Scope { children: Children(Vec::new()), plan: None, parent };
        };
        assert!(self.depth < 64, "di: creates nest too deep");
        let cx = Cx { registry: self.registry, depth: self.depth + 1 };
        let plan = M::share_plan::<P>(erased);
        let mut children = Children(Vec::with_capacity(plan.slots.len()));
        for ctor in &plan.ctors {
            children.0.push(M::run_ctor(ctor, cx, &mut parent));
        }
        Scope { children, plan: Some(plan), parent }
    }
}

pub struct Attached<'r, P: 'static, C, M: Mode> {
    plan: &'r mut PlanData<M, P>,
    slot: usize,
    component: PhantomData<fn(&mut C)>,
}

impl<P: 'static, C: 'static, M: Mode> Attached<'_, P, C, M> {
    fn list<E: 'static>(&mut self) -> &mut Vec<HookEntry<M, P, E>> {
        let id = TypeId::of::<E>();
        let index = match self.plan.events.iter().position(|(event, _)| *event == id) {
            Some(index) => index,
            None => {
                self.plan.events.push((id, M::new_hook_list::<P, E>()));
                self.plan.events.len() - 1
            }
        };
        M::hook_list_mut::<P, E>(&mut self.plan.events[index].1).expect("a hook list is stored under its event type")
    }

    /// Valid in every mode.
    pub fn on_send<E: 'static>(mut self, hook: impl Fn(&mut P, &mut C, &mut E) + Send + Sync + 'static) -> Self {
        let slot = self.slot;
        let call = M::hook_send(move |parent: &mut P, component: &mut dyn Any, event: &mut E| {
            hook(parent, component.downcast_mut::<C>().expect("the slot's component type"), event)
        });
        self.list::<E>().push(HookEntry { slot, call });
        self
    }
}

impl<P: 'static, C: 'static> Attached<'_, P, C, Local> {
    pub fn on<E: 'static>(mut self, hook: impl Fn(&mut P, &mut C, &mut E) + 'static) -> Self {
        let slot = self.slot;
        let call: Box<dyn Fn(&mut P, &mut dyn Any, &mut E)> =
            Box::new(move |parent: &mut P, component: &mut dyn Any, event: &mut E| {
                hook(parent, component.downcast_mut::<C>().expect("the slot's component type"), event)
            });
        self.list::<E>().push(HookEntry { slot, call });
        self
    }
}

struct Children<M: Mode>(Vec<Box<M::Slot>>);

impl<M: Mode> Drop for Children<M> {
    fn drop(&mut self) {
        while let Some(slot) = self.0.pop() {
            drop(slot);
        }
    }
}

pub struct Scope<P: 'static, M: Mode = Local> {
    children: Children<M>,
    plan: Option<M::Plan<P>>,
    parent: P,
}

impl<P: 'static, M: Mode> Scope<P, M> {
    pub fn get<C: 'static>(&self) -> Option<&C> {
        self.children.0.iter().find_map(|slot| M::slot_ref(slot).downcast_ref())
    }

    pub fn emit<E: 'static>(&mut self, event: &mut E) {
        let Some(plan) = &self.plan else { return };
        let id = TypeId::of::<E>();
        let Some((_, list)) = plan.events.iter().find(|(event, _)| *event == id) else { return };
        let Some(hooks) = M::hook_list::<P, E>(list) else { return };
        for hook in hooks {
            M::run_hook(&hook.call, &mut self.parent, M::slot_any(&mut *self.children.0[hook.slot]), event);
        }
    }
}

impl<P: 'static, M: Mode> Deref for Scope<P, M> {
    type Target = P;
    fn deref(&self) -> &P {
        &self.parent
    }
}

impl<P: 'static, M: Mode> DerefMut for Scope<P, M> {
    fn deref_mut(&mut self) -> &mut P {
        &mut self.parent
    }
}
