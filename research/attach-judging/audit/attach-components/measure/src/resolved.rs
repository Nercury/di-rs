//! A variant of `di` kept for comparison, not part of the product: hook lists resolved in advance.
//!
//! In `di` a scope finds the hooks of an event by the event's `TypeId` on every `emit`. Here the
//! parent type declares its events as a struct of hook lists ([`Host::Hooks`]), the plan holds
//! one such struct, and `emit` names a field of it. That removes the lookup and one downcast per
//! `emit`. The price is that every parent type implements a trait of the library, and that only
//! the crate of the parent type can add an event to it.
//!
//! Only what the use-time measurement needs is here: registration, creation and `emit`, plus the
//! four mods of the scenario rebuilt on it with the scenario's own types.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt::Write;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use editor_core::{Theme, Window};
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

type Slot = Box<dyn Any>;
type ComponentHook<P, E> = Box<dyn Fn(&mut P, &mut dyn Any, &mut E)>;

/// As in `di`: the hook gets the component in `slot`.
struct Hook<P, E> {
    slot: usize,
    call: ComponentHook<P, E>,
}

/// A parent type names the struct that holds one [`Hooks`] list per event of its scopes.
pub trait Host: 'static {
    type Hooks: Default + 'static;
}

pub struct Hooks<P, E>(Vec<Hook<P, E>>);

impl<P, E> Default for Hooks<P, E> {
    fn default() -> Self {
        Hooks(Vec::new())
    }
}

type Patch<P> = Box<dyn Fn(&Registry, &mut P)>;
type Constructor<P> = Box<dyn Fn(&Registry, &mut P) -> Slot>;

enum Mod<P> {
    Patch(Patch<P>),
    Attach(Constructor<P>),
}

struct Plan<P: Host> {
    mods: Vec<Mod<P>>,
    slots: usize,
    hooks: P::Hooks,
}

#[derive(Default)]
pub struct Registry {
    plans: HashMap<TypeId, Rc<dyn Any>>,
}

impl Registry {
    fn plan_mut<P: Host>(&mut self) -> &mut Plan<P> {
        let plan = self
            .plans
            .entry(TypeId::of::<P>())
            .or_insert_with(|| Rc::new(Plan::<P> { mods: Vec::new(), slots: 0, hooks: P::Hooks::default() }));
        Rc::get_mut(plan).expect("no scope is alive").downcast_mut().expect("a plan is stored under its parent type")
    }

    pub fn patch<P: Host>(&mut self, patch: impl Fn(&Registry, &mut P) + 'static) {
        self.plan_mut::<P>().mods.push(Mod::Patch(Box::new(patch)));
    }

    pub fn attach<P: Host, C: 'static>(
        &mut self,
        constructor: impl Fn(&Registry, &mut P) -> C + 'static,
    ) -> Attached<'_, P, C> {
        let plan = self.plan_mut::<P>();
        let slot = plan.slots;
        plan.slots += 1;
        plan.mods.push(Mod::Attach(Box::new(move |registry, parent| Box::new(constructor(registry, parent)))));
        Attached { plan, slot, component: PhantomData }
    }

    pub fn create<P: Host>(&self, mut parent: P) -> Scope<P> {
        let Some(plan) = self.plans.get(&TypeId::of::<P>()) else {
            return Scope { children: Vec::new(), plan: None, parent };
        };
        let plan = Rc::clone(plan).downcast::<Plan<P>>().unwrap_or_else(|_| unreachable!());
        let mut children = Vec::with_capacity(plan.slots);
        for registered in &plan.mods {
            match registered {
                Mod::Patch(patch) => patch(self, &mut parent),
                Mod::Attach(constructor) => children.push(constructor(self, &mut parent)),
            }
        }
        Scope { children, plan: Some(plan), parent }
    }
}

pub struct Attached<'r, P: Host, C> {
    plan: &'r mut Plan<P>,
    slot: usize,
    component: PhantomData<fn(&mut C)>,
}

impl<P: Host, C: 'static> Attached<'_, P, C> {
    /// `list` picks the event's field of the parent's hook struct.
    pub fn on<E>(
        self,
        list: impl FnOnce(&mut P::Hooks) -> &mut Hooks<P, E>,
        hook: impl Fn(&mut P, &mut C, &mut E) + 'static,
    ) -> Self {
        let call = move |parent: &mut P, component: &mut dyn Any, event: &mut E| {
            let component = component.downcast_mut::<C>().expect("a slot holds the component type registered for it");
            hook(parent, component, event);
        };
        list(&mut self.plan.hooks).0.push(Hook { slot: self.slot, call: Box::new(call) });
        self
    }
}

pub struct Scope<P: Host> {
    children: Vec<Slot>,
    plan: Option<Rc<Plan<P>>>,
    parent: P,
}

impl<P: Host> Scope<P> {
    /// Runs the hooks of the list that `list` picks: a field access, no lookup.
    pub fn emit<E>(&mut self, list: impl FnOnce(&P::Hooks) -> &Hooks<P, E>, event: &mut E) {
        let Some(plan) = &self.plan else { return };
        for hook in &list(&plan.hooks).0 {
            (hook.call)(&mut self.parent, &mut *self.children[hook.slot], event);
        }
    }
}

impl<P: Host> Deref for Scope<P> {
    type Target = P;

    fn deref(&self) -> &P {
        &self.parent
    }
}

impl<P: Host> DerefMut for Scope<P> {
    fn deref_mut(&mut self) -> &mut P {
        &mut self.parent
    }
}

// The scenario on this variant. The events are copies, because only the crate that defines an
// event of the scenario can construct it. What the base crate would write:

pub struct Resized {
    #[allow(dead_code)]
    pub from: (u32, u32),
    #[allow(dead_code)]
    pub to: (u32, u32),
}

pub struct Render {
    pub out: String,
}

#[derive(Default)]
pub struct WindowHooks {
    resized: Hooks<Window, Resized>,
    render: Hooks<Window, Render>,
}

impl Host for Window {
    type Hooks = WindowHooks;
}

pub fn resize(window: &mut Scope<Window>, width: u32, height: u32) {
    let mut resized = Resized { from: window.size, to: (width, height) };
    window.size = resized.to;
    window.emit(|hooks| &hooks.resized, &mut resized);
}

pub fn render(window: &mut Scope<Window>) -> String {
    let theme = match window.theme {
        Theme::Light => "light",
        Theme::Dark => "dark",
    };
    let mut render = Render { out: String::with_capacity(64) };
    let _ = write!(render.out, "{} {}x{} {theme}", window.title, window.size.0, window.size.1);
    window.emit(|hooks| &hooks.render, &mut render);
    render.out
}

// What `mod-statusbar` would write:

pub struct Refresh;

#[derive(Default)]
pub struct StatusBarHooks {
    refresh: Hooks<StatusBar, Refresh>,
}

impl Host for StatusBar {
    type Hooks = StatusBarHooks;
}

fn render_bar(bar: &mut Scope<StatusBar>, out: &mut String) {
    bar.emit(|hooks| &hooks.refresh, &mut Refresh);
    out.push_str("status[");
    for (index, segment) in bar.segments.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(segment);
    }
    out.push(']');
}

/// The registrations of the four mods, in the app's order.
pub fn all_mods() -> Registry {
    let mut registry = Registry::default();
    registry.patch(|_, window: &mut Window| window.theme = Theme::Dark);
    registry
        .attach(|_, _: &mut Window| Logger::new(None))
        .on(|hooks| &mut hooks.resized, |_, logger, _| logger.resizes += 1)
        .on(
            |hooks| &mut hooks.render,
            |_, logger, render| {
                let _ = write!(render.out, " resizes={}", logger.resizes);
            },
        );
    registry.attach(|registry, _: &mut Window| registry.create(StatusBar::new(None))).on(
        |hooks| &mut hooks.render,
        |_, bar: &mut Scope<StatusBar>, render| {
            render.out.push(' ');
            render_bar(bar, &mut render.out);
        },
    );
    registry
        .attach(|_, bar: &mut StatusBar| {
            bar.segments.push("clock".to_string());
            Clock::new(None)
        })
        .on(|hooks| &mut hooks.refresh, |_, clock, _| clock.refreshes += 1);
    registry
}
