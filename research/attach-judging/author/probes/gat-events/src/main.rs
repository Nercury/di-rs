//! Idea probe: events of the components direction whose payload may borrow. The event is a
//! `'static` marker type (the key); its payload is a generic associated type.
#![forbid(unsafe_code)]

use std::any::{Any, TypeId};

pub trait Event: 'static {
    type Args<'a>;
}

type Hook<P, E> = Box<dyn for<'a> Fn(&mut P, &mut dyn Any, &mut <E as Event>::Args<'a>)>;

/// Hooks of one parent type: per event type a `Vec<(slot, Hook<P, E>)>`.
pub struct Plan<P> {
    events: Vec<(TypeId, Box<dyn Any>)>,
    _parent: std::marker::PhantomData<fn(&mut P)>,
}

impl<P: 'static> Plan<P> {
    pub fn new() -> Self {
        Plan { events: Vec::new(), _parent: std::marker::PhantomData }
    }

    /// A hook of the component in `slot`, of type `C`.
    pub fn on<E: Event, C: 'static>(
        &mut self,
        slot: usize,
        hook: impl for<'a> Fn(&mut P, &mut C, &mut E::Args<'a>) + 'static,
    ) {
        let id = TypeId::of::<E>();
        let index = match self.events.iter().position(|(event, _)| *event == id) {
            Some(index) => index,
            None => {
                self.events.push((id, Box::new(Vec::<(usize, Hook<P, E>)>::new())));
                self.events.len() - 1
            }
        };
        let hooks: &mut Vec<(usize, Hook<P, E>)> = self.events[index].1.downcast_mut().unwrap();
        hooks.push((
            slot,
            Box::new(move |parent, component, args| hook(parent, component.downcast_mut::<C>().unwrap(), args)),
        ));
    }

    pub fn emit<E: Event>(&self, parent: &mut P, components: &mut [Box<dyn Any>], args: &mut E::Args<'_>) {
        let id = TypeId::of::<E>();
        let Some((_, hooks)) = self.events.iter().find(|(event, _)| *event == id) else { return };
        let hooks: &Vec<(usize, Hook<P, E>)> = hooks.downcast_ref().unwrap();
        for (slot, hook) in hooks {
            hook(parent, &mut *components[*slot], args);
        }
    }
}

// ---- core: an event that lends the caller's buffer ----
pub struct Window {
    pub title: String,
}

pub enum Render {}
pub struct RenderArgs<'a> {
    pub out: &'a mut String,
}
impl Event for Render {
    type Args<'a> = RenderArgs<'a>;
}

pub enum Resized {}
impl Event for Resized {
    type Args<'a> = (u32, u32);
}

// ---- a mod: plain state ----
struct Logger {
    resizes: u32,
}

fn main() {
    let mut plan = Plan::<Window>::new();
    // The event is named by turbofish; the payload type needs no annotation.
    plan.on::<Resized, Logger>(0, |_, logger, _| logger.resizes += 1);
    plan.on::<Render, Logger>(0, |window, logger, render| {
        render.out.push_str(&format!("{} resizes={}", window.title, logger.resizes));
    });

    let mut window = Window { title: "main".to_string() };
    let mut components: Vec<Box<dyn Any>> = vec![Box::new(Logger { resizes: 0 })];
    plan.emit::<Resized>(&mut window, &mut components, &mut (1, 2));
    plan.emit::<Resized>(&mut window, &mut components, &mut (3, 4));
    let mut out = String::from("> "); // the caller's buffer, borrowed by the event
    plan.emit::<Render>(&mut window, &mut components, &mut RenderArgs { out: &mut out });
    println!("{out}");
}
