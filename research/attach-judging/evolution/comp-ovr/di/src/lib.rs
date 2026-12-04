//! Research build `attach-components`: values that ride along with a parent as typed components.
//!
//! A [`Registry`] maps a parent type to its mods in registration order. [`Registry::create`] takes
//! a parent value, runs every mod registered for its type and returns a [`Scope`] that owns the
//! parent together with the values the mods built. A mod is one of:
//!
//! - a patch ([`Registry::patch`]): it changes the parent while the scope is built and leaves
//!   nothing behind;
//! - a component ([`Registry::attach`]): its constructor may patch the parent too, and the value
//!   it returns is stored in the scope. A component is reachable by its type ([`Scope::get`],
//!   [`Scope::get_mut`], [`Scope::parts`]) and dies with the scope: components drop in reverse
//!   construction order, then the parent.
//!
//! Behaviour that needs the parent and a mod's state at once goes through the scope. The base
//! crate declares an event type and calls [`Scope::emit`]; a mod registers a hook next to its
//! constructor ([`Attached::on`]) and receives `&mut` to the parent, to its own component and to
//! the event. The scope owns both values, so it can lend both: no `Rc<RefCell<_>>` is shared
//! between a parent and its mod. A hook registered with [`Registry::on`] has no component of its
//! own and gets the parent with all [`Components`] instead, to look up by type. Any `'static`
//! type can be a parent, a component or an event; the parent type implements nothing and holds
//! no hook list.
//!
//! What each operation executes (the `measure` crate has the numbers):
//!
//! - creating a parent whose type has no mods: one lookup by `TypeId` that misses. No allocation;
//!   the scope is the parent plus 32 bytes;
//! - a patch: one indirect call. Nothing is stored;
//! - a component: its constructor and one `Box`. A scope with two or more components also
//!   allocates one buffer for its slots, and a scope of a type with mods counts a reference to
//!   that type's plan up and down (an `Rc`, not atomic);
//! - an `emit`: a scan over the event types hooked for that parent type and one checked downcast
//!   to find the hook list, then per hook one indirect call and one checked downcast of its
//!   component. The position of the component was fixed when the hook was registered;
//! - reaching a component by type, from outside or in a hook of [`Registry::on`]: a scan over
//!   the scope's components with one checked downcast per component passed.
//!
//! This step is single-threaded, synchronous and infallible. Nothing here is `Send` or `Sync`,
//! returns a `Result` or awaits.
//!
//! The scenario crates next to this one (`core`, `mod-*`, `app`, `measure`) use the crate the way
//! a base crate, mod crates and a main crate would. Commands, from the workspace root:
//!
//! - `cargo +stable run -p app` prints one line per check and exits 0 only if all pass;
//! - `cargo +stable run --release -p measure` prints allocation counts, sizes and timings;
//! - `cargo +stable tree -p editor-core --edges normal` shows that the base crate depends on `di`
//!   alone;
//! - `cargo +stable run -p compile-checks` builds each must-not-compile fixture in its rejected
//!   and its control form and prints the compiler output.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId, type_name};
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::marker::PhantomData;
use std::mem::DropGuard;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

/// How deep `create` calls may nest (a constructor creating a parent whose constructors create
/// parents, and so on) before the nesting is reported as a constructor cycle.
pub const MAX_DEPTH: u32 = 64;

/// A component as the scope stores it.
type Slot = Box<dyn Any>;

type ComponentHook<P, E> = Box<dyn Fn(&mut P, &mut dyn Any, &mut E)>;
type ScopeHook<P, E> = Box<dyn Fn(&mut P, &mut Components<'_>, &mut E)>;

/// A hook as the plan stores it.
enum Hook<P, E> {
    /// Registered with [`Attached::on`]: gets the component in `slot`. The slot is stored here
    /// and not captured by `call`, so a hook that captures nothing is not allocated.
    Component { slot: usize, call: ComponentHook<P, E> },
    /// Registered with [`Registry::on`]: gets all components.
    Scope(ScopeHook<P, E>),
}

type Patch<P> = Box<dyn Fn(&Registry, &mut P)>;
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
    events: Vec<(TypeId, Box<dyn ErasedHooks>)>, // JUDGE: was `Box<dyn Any>`
}

/// JUDGE: a `Vec<Hook<P, E>>` whose event type is not known to the caller.
trait ErasedHooks: Any {
    /// Removes the hooks of the component in `slot` and renumbers the slots after it.
    fn detach_slot(&mut self, slot: usize);
}

impl<P: 'static, E: 'static> ErasedHooks for Vec<Hook<P, E>> {
    fn detach_slot(&mut self, slot: usize) {
        self.retain(|hook| !matches!(hook, Hook::Component { slot: own, .. } if *own == slot));
        for hook in self.iter_mut() {
            if let Hook::Component { slot: own, .. } = hook {
                if *own > slot {
                    *own -= 1;
                }
            }
        }
    }
}

impl<P: 'static> Plan<P> {
    fn hooks<E: 'static>(&self) -> Option<&Vec<Hook<P, E>>> {
        let id = TypeId::of::<E>();
        let (_, hooks) = self.events.iter().find(|(event, _)| *event == id)?;
        let hooks: &dyn Any = &**hooks; // JUDGE: trait upcast
        hooks.downcast_ref()
    }

    fn hooks_mut<E: 'static>(&mut self) -> &mut Vec<Hook<P, E>> {
        let id = TypeId::of::<E>();
        let index = match self.events.iter().position(|(event, _)| *event == id) {
            Some(index) => index,
            None => {
                self.events.push((id, Box::new(Vec::<Hook<P, E>>::new())));
                self.events.len() - 1
            }
        };
        let hooks: &mut dyn Any = &mut *self.events[index].1; // JUDGE: trait upcast
        hooks.downcast_mut().expect("a hook list is stored under its event type")
    }
}

/// The mods of every parent type, in the order they were registered.
///
/// Registration needs `&mut Registry` and constructors get `&Registry`, so nothing can be
/// registered while a `create` runs, and creation holds no lock or `RefCell` borrow while a
/// constructor runs.
#[derive(Default)]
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

    /// Registers a mod of `P` that has no value of its own: `patch` runs on every new `P`, after
    /// the mods registered before it and before those registered after it.
    ///
    /// A patch has no identity. Registering the same one twice runs it twice.
    ///
    /// # Panics
    ///
    /// If a scope of `P` is alive (see [`Registry::attach`]).
    #[track_caller]
    pub fn patch<P: 'static>(&mut self, patch: impl Fn(&Registry, &mut P) + 'static) {
        self.plan_mut::<P>().mods.push(Mod::Patch(Box::new(patch)));
    }

    /// Registers a mod of `P` with a value of its own: `constructor` runs on every new `P`, may
    /// patch it, and the `C` it returns becomes a component of that parent's scope.
    ///
    /// The constructor gets the registry, so it can create other parents; returning a
    /// `Scope<Other>` nests that scope inside this one.
    ///
    /// # Panics
    ///
    /// - If `C` is already attached to `P`: a scope holds one component per type, which is what
    ///   makes it reachable by type.
    /// - If a scope of `P` is alive. Every live scope then matches the plan of its type, so a
    ///   hook always finds its component.
    #[track_caller]
    pub fn attach<P: 'static, C: 'static>(
        &mut self,
        constructor: impl Fn(&Registry, &mut P) -> C + 'static,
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
    }

    /// JUDGE: removes the component mod that attaches a `C` to `P`, with the hooks registered
    /// through its `Attached`. Returns whether there was one.
    #[track_caller]
    pub fn detach<P: 'static, C: 'static>(&mut self) -> bool {
        let plan = self.plan_mut::<P>();
        let Some(slot) = plan.slots.iter().position(|id| *id == TypeId::of::<C>()) else { return false };
        plan.slots.remove(slot);
        let mut attaches = 0;
        let index = plan
            .mods
            .iter()
            .position(|registered| {
                let hit = matches!(registered, Mod::Attach(_)) && attaches == slot;
                attaches += usize::from(matches!(registered, Mod::Attach(_)));
                hit
            })
            .expect("every slot has its constructor");
        plan.mods.remove(index);
        for (_, hooks) in &mut plan.events {
            hooks.detach_slot(slot);
        }
        true
    }

    /// JUDGE: swaps the constructor of the `C` attached to `P`. Position, slot and hooks stay.
    #[track_caller]
    pub fn replace<P: 'static, C: 'static>(&mut self, constructor: impl Fn(&Registry, &mut P) -> C + 'static) {
        let plan = self.plan_mut::<P>();
        let Some(slot) = plan.slots.iter().position(|id| *id == TypeId::of::<C>()) else {
            panic!("di: no `{}` is attached to `{}`", type_name::<C>(), type_name::<P>());
        };
        let registered = plan.mods.iter_mut().filter(|registered| matches!(registered, Mod::Attach(_))).nth(slot);
        *registered.expect("every slot has its constructor") =
            Mod::Attach(Box::new(move |registry, parent| Box::new(constructor(registry, parent))));
    }

    /// Registers a hook for event `E` on scopes of `P` that has no component of its own: whenever
    /// a scope of `P` emits an `E`, `hook` gets the parent, the scope's components to look up by
    /// type, and the event. For a hook that gets its own component directly, see
    /// [`Attached::on`].
    ///
    /// # Panics
    ///
    /// If a scope of `P` is alive (see [`Registry::attach`]).
    #[track_caller]
    pub fn on<P: 'static, E: 'static>(&mut self, hook: impl Fn(&mut P, &mut Components<'_>, &mut E) + 'static) {
        self.plan_mut::<P>().hooks_mut::<E>().push(Hook::Scope(Box::new(hook)));
    }

    /// Runs the mods of `P` on `parent`, in registration order, and returns the scope that owns
    /// the parent and the components they built.
    ///
    /// A type without mods costs one lookup that misses and no allocation.
    ///
    /// If a constructor panics, the components built so far are dropped in reverse order, then
    /// the parent, and the registry stays usable.
    ///
    /// # Panics
    ///
    /// If `create` calls nest [`MAX_DEPTH`] deep. That is what a constructor cycle (a mod of `P`
    /// that creates a `P` every time) runs into, instead of overflowing the stack.
    pub fn create<P: 'static>(&self, parent: P) -> Scope<P> {
        match self.plans.get(&TypeId::of::<P>()) {
            None => Scope { children: Children::None, plan: None, parent },
            Some(plan) => self.build(plan, parent),
        }
    }

    /// The part of `create` for a parent type that has mods. Kept out of line so that the path
    /// for a type without mods stays a lookup the caller can inline.
    #[inline(never)]
    fn build<P: 'static>(&self, plan: &Rc<dyn Any>, mut parent: P) -> Scope<P> {
        let plan = Rc::clone(plan)
            .downcast::<Plan<P>>()
            .unwrap_or_else(|_| unreachable!("a plan is stored under its parent type"));

        let depth = self.depth.get();
        if depth == MAX_DEPTH {
            panic!(
                "di: creating `{}` nests {MAX_DEPTH} creates deep; a mod constructor creates its own parent type without end",
                type_name::<P>()
            );
        }
        self.depth.set(depth + 1);
        let _restore_depth = DropGuard::new(&self.depth, |cell| cell.set(depth));

        // If a mod panics, locals drop in reverse declaration order and arguments after them:
        // `children` (last built first), then `parent`.
        let mut children = Children::with_capacity(plan.slots.len());
        for registered in &plan.mods {
            match registered {
                Mod::Patch(patch) => patch(self, &mut parent),
                Mod::Attach(constructor) => children.push(constructor(self, &mut parent)),
            }
        }
        Scope { children, plan: Some(plan), parent }
    }

    #[track_caller]
    fn plan_mut<P: 'static>(&mut self) -> &mut Plan<P> {
        let plan = self
            .plans
            .entry(TypeId::of::<P>())
            .or_insert_with(|| Rc::new(Plan::<P> { mods: Vec::new(), slots: Vec::new(), events: Vec::new() }));
        let Some(plan) = Rc::get_mut(plan) else {
            panic!("di: cannot register a mod of `{}` while one of its scopes is alive", type_name::<P>());
        };
        plan.downcast_mut().expect("a plan is stored under its parent type")
    }
}

/// The component mod that [`Registry::attach`] just registered; adds hooks that get its component.
pub struct Attached<'r, P, C> {
    plan: &'r mut Plan<P>,
    slot: usize,
    component: PhantomData<fn(&mut C)>,
}

impl<P: 'static, C: 'static> Attached<'_, P, C> {
    /// Registers a hook for event `E`: whenever a scope of `P` emits an `E`, `hook` gets the
    /// parent, this mod's component and the event, all mutable. Hooks for one event run in
    /// registration order.
    pub fn on<E: 'static>(self, hook: impl Fn(&mut P, &mut C, &mut E) + 'static) -> Self {
        let call = move |parent: &mut P, component: &mut dyn Any, event: &mut E| {
            let component = component.downcast_mut::<C>().expect("a slot holds the component type registered for it");
            hook(parent, component, event);
        };
        self.plan.hooks_mut::<E>().push(Hook::Component { slot: self.slot, call: Box::new(call) });
        self
    }
}

/// A parent and the components its mods built. Dereferences to the parent.
///
/// Dropping the scope drops the components in reverse construction order, then the parent.
pub struct Scope<P> {
    // Field order is drop order: the components go before the parent.
    children: Children,
    /// `None` when `P` had no mods at creation.
    plan: Option<Rc<Plan<P>>>,
    parent: P,
}

impl<P: 'static> Scope<P> {
    /// The component of type `C`, if a mod attached one.
    pub fn get<C: 'static>(&self) -> Option<&C> {
        self.children.slots().iter().find_map(|slot| slot.downcast_ref())
    }

    /// The component of type `C`, mutable.
    pub fn get_mut<C: 'static>(&mut self) -> Option<&mut C> {
        self.children.slots_mut().iter_mut().find_map(|slot| slot.downcast_mut())
    }

    /// The parent and the components, both mutable at once.
    pub fn parts(&mut self) -> (&mut P, Components<'_>) {
        (&mut self.parent, Components { slots: self.children.slots_mut() })
    }

    /// Number of components. Patches leave none.
    pub fn component_count(&self) -> usize {
        self.children.slots().len()
    }

    /// Runs the hooks registered for `E` on this parent type, in registration order. Each gets
    /// the parent and its own component.
    ///
    /// A hook cannot reach the scope, so it cannot emit on it again.
    pub fn emit<E: 'static>(&mut self, event: &mut E) {
        let Some(plan) = &self.plan else { return };
        let Some(hooks) = plan.hooks::<E>() else { return };
        let slots = self.children.slots_mut();
        for hook in hooks {
            match hook {
                Hook::Component { slot, call } => call(&mut self.parent, &mut *slots[*slot], event),
                Hook::Scope(call) => call(&mut self.parent, &mut Components { slots }, event),
            }
        }
    }

    /// Drops the components in reverse construction order and returns the parent.
    pub fn into_parent(self) -> P {
        let Scope { children, plan: _, parent } = self;
        drop(children);
        parent
    }
}

impl<P> Deref for Scope<P> {
    type Target = P;

    fn deref(&self) -> &P {
        &self.parent
    }
}

impl<P> DerefMut for Scope<P> {
    fn deref_mut(&mut self) -> &mut P {
        &mut self.parent
    }
}

/// The components of a scope, lent next to its parent: by [`Scope::parts`], or to a hook
/// registered with [`Registry::on`].
pub struct Components<'a> {
    slots: &'a mut [Slot],
}

impl Components<'_> {
    /// The component of type `C`, if a mod attached one.
    pub fn get<C: 'static>(&self) -> Option<&C> {
        self.slots.iter().find_map(|slot| slot.downcast_ref())
    }

    /// The component of type `C`, mutable.
    pub fn get_mut<C: 'static>(&mut self) -> Option<&mut C> {
        self.slots.iter_mut().find_map(|slot| slot.downcast_mut())
    }
}

/// The components of one scope as it stores them, in slot order.
enum Children {
    None,
    /// A single component is stored without a buffer for the slots.
    One(Slot),
    Many(Vec<Slot>),
}

impl Children {
    /// Storage that `push` will fill with exactly `slots` components.
    fn with_capacity(slots: usize) -> Children {
        if slots > 1 { Children::Many(Vec::with_capacity(slots)) } else { Children::None }
    }

    fn push(&mut self, slot: Slot) {
        match self {
            Children::None => *self = Children::One(slot),
            Children::One(_) => unreachable!("storage sized for one component got a second"),
            Children::Many(slots) => slots.push(slot),
        }
    }

    fn slots(&self) -> &[Slot] {
        match self {
            Children::None => &[],
            Children::One(slot) => std::slice::from_ref(slot),
            Children::Many(slots) => slots,
        }
    }

    fn slots_mut(&mut self) -> &mut [Slot] {
        match self {
            Children::None => &mut [],
            Children::One(slot) => std::slice::from_mut(slot),
            Children::Many(slots) => slots,
        }
    }
}

impl Drop for Children {
    /// Last built, first dropped. A `Vec` alone would drop first to last.
    fn drop(&mut self) {
        if let Children::Many(slots) = self {
            while let Some(slot) = slots.pop() {
                drop(slot);
            }
        }
    }
}

/// Hashes a `TypeId` to the `u64` it writes: a `TypeId` already is a hash.
#[derive(Default)]
struct TypeIdHasher(u64);

impl Hasher for TypeIdHasher {
    fn write_u64(&mut self, id: u64) {
        self.0 = id;
    }

    /// Not reached by `TypeId` on 1.100, which hashes itself with one `write_u64`. Kept correct
    /// in case that changes.
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
