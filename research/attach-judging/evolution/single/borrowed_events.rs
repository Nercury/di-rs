// attach-components: every event type is `'static` (hook lists are keyed by the event's TypeId),
// so an event cannot lend a buffer or the registry: `Render { out: String }` owns its String.
// Can that corner be left without a redesign? Probe: events as a FAMILY (a `'static` marker with
// a generic associated type), hooks stored as `dyn for<'a> Fn(.., &mut E::Data<'a>)`.
use std::any::{Any, TypeId};
use std::fmt::Write;

pub trait Event: 'static {
    type Data<'a>;
}

type Hook<P, E> = Box<dyn for<'a> Fn(&mut P, &mut dyn Any, &mut <E as Event>::Data<'a>)>;

pub struct Plan<P> {
    events: Vec<(TypeId, Box<dyn Any>)>,
    _parent: std::marker::PhantomData<fn(&mut P)>,
}

impl<P: 'static> Plan<P> {
    pub fn on<C: 'static, E: Event>(&mut self, hook: impl for<'a> Fn(&mut P, &mut C, &mut E::Data<'a>) + 'static) {
        let call: Hook<P, E> = Box::new(move |parent, component, data| {
            hook(parent, component.downcast_mut::<C>().expect("component type"), data)
        });
        let id = TypeId::of::<E>();
        match self.events.iter_mut().find(|(event, _)| *event == id) {
            Some((_, list)) => list.downcast_mut::<Vec<Hook<P, E>>>().unwrap().push(call),
            None => self.events.push((id, Box::new(vec![call]))),
        }
    }

    pub fn emit<E: Event>(&self, parent: &mut P, component: &mut dyn Any, data: &mut E::Data<'_>) {
        let id = TypeId::of::<E>();
        let Some((_, list)) = self.events.iter().find(|(event, _)| *event == id) else { return };
        for hook in list.downcast_ref::<Vec<Hook<P, E>>>().unwrap() {
            hook(parent, component, data);
        }
    }
}

// The base crate: an event that LENDS the output buffer.
pub struct Window {
    pub title: String,
}
pub struct Render;
pub struct RenderData<'a> {
    pub out: &'a mut String,
}
impl Event for Render {
    type Data<'a> = RenderData<'a>;
}

// A mod.
pub struct Logger {
    pub resizes: u32,
}

fn main() {
    let mut plan = Plan::<Window> { events: Vec::new(), _parent: std::marker::PhantomData };
    // As a mod author would write it:
    #[cfg(not(annotated))]
    plan.on::<Logger, Render>(|_, logger, render| {
        let _ = write!(render.out, " resizes={}", logger.resizes);
    });
    #[cfg(annotated)]
    plan.on::<Logger, Render>(|_: &mut Window, logger: &mut Logger, render: &mut RenderData<'_>| {
        let _ = write!(render.out, " resizes={}", logger.resizes);
    });

    let mut window = Window { title: "main".to_string() };
    let mut logger = Logger { resizes: 2 };
    let mut out = String::from("main");
    plan.emit::<Render>(&mut window, &mut logger, &mut RenderData { out: &mut out });
    assert_eq!(out, "main resizes=2");
    println!("borrowed event ok: {out} ({})", window.title);
}
