// Graft probe: can a mod crate's registration function be written so that later parameters of
// the registry (an error type, a thread mode) do NOT appear in its signature?
// The three runtime candidates all have `fn register(r: &mut di::Builder)` / `&mut Registry`,
// and `Builder<E = !>` then breaks every mod crate for an app with errors (E0308).
// Here mods are written against one trait, `Registrar`; the error type is an associated type.
// A lean-erased-like toy registry implements it for every error type.
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::marker::PhantomData;

/// What a constructor gets: it can create other parents.
pub trait Context: Copy {
    type Error;
    fn try_create<P: 'static>(self, parent: P) -> Result<Scope<P>, Self::Error>;
}

/// What a mod crate registers into. Written once, implemented by every flavour of builder.
pub trait Registrar {
    type Error: 'static;
    type Cx<'a>: Context<Error = Self::Error>;

    /// An infallible constructor.
    fn attach<P: 'static, C: 'static>(&mut self, constructor: impl for<'a> Fn(Self::Cx<'a>, &mut P) -> C + 'static);

    /// A constructor that fails with its own error type.
    fn try_attach<P: 'static, C: 'static, X>(
        &mut self,
        constructor: impl for<'a> Fn(Self::Cx<'a>, &mut P) -> Result<C, X> + 'static,
    ) where
        Self::Error: From<X>;
}

// ---- a toy registry in the shape of attach-lean-erased ------------------------------------------

type Mod<P, E> = Box<dyn for<'a> Fn(Cx<'a, E>, &mut P) -> Result<Box<dyn Any>, E>>;

pub struct Builder<E = !> {
    tables: HashMap<TypeId, Box<dyn Any>>,
    error: PhantomData<fn() -> E>,
}
pub struct Registry<E = !>(Builder<E>);
pub struct Cx<'r, E = !>(&'r Registry<E>);
impl<E> Clone for Cx<'_, E> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<E> Copy for Cx<'_, E> {}

pub struct Scope<P> {
    pub children: Vec<Box<dyn Any>>,
    pub parent: P,
}

impl<E: 'static> Builder<E> {
    pub fn new() -> Self {
        Builder { tables: HashMap::new(), error: PhantomData }
    }
    fn push<P: 'static>(&mut self, erased: Mod<P, E>) {
        let table = self.tables.entry(TypeId::of::<P>()).or_insert_with(|| Box::new(Vec::<Mod<P, E>>::new()));
        table.downcast_mut::<Vec<Mod<P, E>>>().unwrap().push(erased);
    }
    pub fn build(self) -> Registry<E> {
        Registry(self)
    }
}

impl<E: 'static> Registrar for Builder<E> {
    type Error = E;
    type Cx<'a> = Cx<'a, E>;

    fn attach<P: 'static, C: 'static>(&mut self, constructor: impl for<'a> Fn(Cx<'a, E>, &mut P) -> C + 'static) {
        self.push::<P>(Box::new(move |cx, parent| Ok(Box::new(constructor(cx, parent)))));
    }

    fn try_attach<P: 'static, C: 'static, X>(
        &mut self,
        constructor: impl for<'a> Fn(Cx<'a, E>, &mut P) -> Result<C, X> + 'static,
    ) where
        E: From<X>,
    {
        self.push::<P>(Box::new(move |cx, parent| Ok(Box::new(constructor(cx, parent)?))));
    }
}

impl<E: 'static> Context for Cx<'_, E> {
    type Error = E;
    fn try_create<P: 'static>(self, parent: P) -> Result<Scope<P>, E> {
        let mut scope = Scope { children: Vec::new(), parent };
        if let Some(table) = self.0.0.tables.get(&TypeId::of::<P>()) {
            for run in table.downcast_ref::<Vec<Mod<P, E>>>().unwrap() {
                scope.children.push(run(self, &mut scope.parent)?);
            }
        }
        Ok(scope)
    }
}

impl<E: 'static> Registry<E> {
    pub fn try_create<P: 'static>(&self, parent: P) -> Result<Scope<P>, E> {
        Cx(self).try_create(parent)
    }
}
impl Registry {
    pub fn create<P: 'static>(&self, parent: P) -> Scope<P> {
        let Ok(scope) = self.try_create(parent);
        scope
    }
}

// ---- mod crates: no error type, no registry type in any signature --------------------------------

pub struct Window {
    pub title: String,
    pub dark: bool,
}
pub struct StatusBar {
    pub segments: Vec<String>,
}

/// mod-theme
pub fn register_theme(r: &mut impl Registrar) {
    r.attach(|_, window: &mut Window| window.dark = true);
}

/// mod-statusbar: creates another parent, so it passes on whatever that create may fail with.
pub fn register_statusbar<R: Registrar>(r: &mut R) {
    r.try_attach(|cx, _: &mut Window| -> Result<Scope<StatusBar>, R::Error> { cx.try_create(StatusBar { segments: Vec::new() }) });
}

/// mod-clock: the only one with an error of its own, and the only bound that mentions it.
#[derive(Debug, PartialEq)]
pub struct NoTimeSource;
pub fn register_clock<R: Registrar>(r: &mut R, time_source: bool)
where
    R::Error: From<NoTimeSource>,
{
    r.try_attach(move |_, bar: &mut StatusBar| {
        if !time_source {
            return Err(NoTimeSource);
        }
        bar.segments.push("clock".to_string());
        Ok(())
    });
}

#[derive(Debug, PartialEq)]
enum AppError {
    Clock(NoTimeSource),
}
impl From<NoTimeSource> for AppError {
    fn from(error: NoTimeSource) -> Self {
        AppError::Clock(error)
    }
}

fn main() {
    // An app without errors: the same mod functions, an infallible create.
    let mut builder = Builder::<!>::new();
    register_theme(&mut builder);
    register_statusbar(&mut builder);
    let window = builder.build().create(Window { title: "main".to_string(), dark: false });
    assert!(window.parent.dark && window.children.len() == 2);

    // An app with errors: the same mod functions again.
    let mut builder = Builder::<AppError>::new();
    register_theme(&mut builder);
    register_statusbar(&mut builder);
    register_clock(&mut builder, false);
    let failed = builder.build().try_create(Window { title: "main".to_string(), dark: false }).map(|_| ());
    assert_eq!(failed, Err(AppError::Clock(NoTimeSource)));
    println!("registrar ok: one set of mod functions served Builder<!> and Builder<AppError> ({})", window.parent.title);
}
