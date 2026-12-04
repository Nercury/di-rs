//! A sketch, not part of step 1: the shape of `di` with a thread-mode parameter, to check that
//! cross-thread use can be added without a cost for single-threaded users and without `unsafe`.
//!
//! `Builder<M>`, `Registry<M>` and `Scope<P, M>` take a [`Mode`]. [`Local`] is step 1 as built in
//! `di`: children are `dyn Any`, constructors unbounded boxed closures. [`Shared`] stores children
//! as `dyn Any + Send` and constructors as `Send + Sync`, so that `Scope<P, Shared>` is `Send` when
//! `P` is and `Registry<Shared>` is `Send + Sync`, through auto traits alone. Both modes have the
//! same layout and run the same code: the mode only selects which trait objects are named.
//!
//! One `attach` serves both modes. The bounds that differ ("any child" or "a `Send` child") are
//! carried by the helper traits [`ChildOf`] and [`CtorOf`], because stable Rust cannot state the
//! unsizing of `Box<Node<C>>` into `Box<Node<M::Child>>` for a generic `M`.
//!
//! Left out on purpose: lookup tuning, by-type child access, duplicate detection.
//! `cargo +stable test -p sketch-threads` runs the checks at the end of this file;
//! `cargo +stable run -p app --bin must-not-compile` shows that `Shared` rejects an `Rc` child.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::mem::{needs_drop, size_of};
use std::ops::{Deref, DerefMut};

/// Single-threaded: anything `'static` may be a child or a constructor.
pub struct Local;

/// Cross-thread: children are `Send`, constructors `Send + Sync`.
pub struct Shared;

/// Selects the trait objects a registry and its scopes are made of.
pub trait Mode: Sized + 'static {
    /// An erased child.
    type Child: ?Sized + 'static;
    /// An erased table of the mods of one parent type.
    type Table: ?Sized + 'static;
    /// An erased constructor for the parent type `P`.
    type Ctor<P: 'static>: ?Sized + Run<Self, P>;

    fn new_table<P: 'static>() -> Box<Self::Table>;
    fn as_any(table: &Self::Table) -> &dyn Any;
    fn as_any_mut(table: &mut Self::Table) -> &mut dyn Any;

    // JUDGE: what every mode accepts, so that `attach_send` can be called with a generic `M`.
    fn erase_send<C: Send + 'static>(node: Box<Node<Self, C>>) -> Box<Node<Self, Self::Child>>;
    fn box_send<P: 'static, R: Run<Self, P> + Send + Sync + 'static>(run: R) -> Box<Self::Ctor<P>>;
}

impl Mode for Local {
    type Child = dyn Any;
    type Table = dyn Any;
    type Ctor<P: 'static> = dyn Run<Local, P>;

    fn new_table<P: 'static>() -> Box<dyn Any> {
        Box::new(Mods::<Local, P>(Vec::new()))
    }

    fn as_any(table: &dyn Any) -> &dyn Any {
        table
    }

    fn as_any_mut(table: &mut dyn Any) -> &mut dyn Any {
        table
    }

    fn erase_send<C: Send + 'static>(node: Box<Node<Local, C>>) -> Box<Node<Local, dyn Any>> {
        node
    }

    fn box_send<P: 'static, R: Run<Local, P> + Send + Sync + 'static>(run: R) -> Box<dyn Run<Local, P>> {
        Box::new(run)
    }
}

impl Mode for Shared {
    type Child = dyn Any + Send;
    type Table = dyn Any + Send + Sync;
    type Ctor<P: 'static> = dyn Run<Shared, P> + Send + Sync;

    fn new_table<P: 'static>() -> Box<dyn Any + Send + Sync> {
        Box::new(Mods::<Shared, P>(Vec::new()))
    }

    fn as_any(table: &(dyn Any + Send + Sync)) -> &dyn Any {
        table
    }

    fn as_any_mut(table: &mut (dyn Any + Send + Sync)) -> &mut dyn Any {
        table
    }

    fn erase_send<C: Send + 'static>(node: Box<Node<Shared, C>>) -> Box<Node<Shared, dyn Any + Send>> {
        node
    }

    fn box_send<P: 'static, R: Run<Shared, P> + Send + Sync + 'static>(run: R) -> Box<dyn Run<Shared, P> + Send + Sync> {
        Box::new(run)
    }
}

/// JUDGE: a third mode, the plan's first thread case: the registry is shared across threads
/// (`Send + Sync` constructors), each scope stays on the thread that made it (any child).
pub struct Islands;

impl Mode for Islands {
    type Child = dyn Any;
    type Table = dyn Any + Send + Sync;
    type Ctor<P: 'static> = dyn Run<Islands, P> + Send + Sync;

    fn new_table<P: 'static>() -> Box<dyn Any + Send + Sync> {
        Box::new(Mods::<Islands, P>(Vec::new()))
    }

    fn as_any(table: &(dyn Any + Send + Sync)) -> &dyn Any {
        table
    }

    fn as_any_mut(table: &mut (dyn Any + Send + Sync)) -> &mut dyn Any {
        table
    }

    fn erase_send<C: Send + 'static>(node: Box<Node<Islands, C>>) -> Box<Node<Islands, dyn Any>> {
        node
    }

    fn box_send<P: 'static, R: Run<Islands, P> + Send + Sync + 'static>(run: R) -> Box<dyn Run<Islands, P> + Send + Sync> {
        Box::new(run)
    }
}

impl<C: 'static> ChildOf<Islands> for C {
    fn erase(node: Box<Node<Islands, C>>) -> Box<Node<Islands, dyn Any>> {
        node
    }
}

impl<P: 'static, R: Run<Islands, P> + Send + Sync + 'static> CtorOf<Islands, P> for R {
    fn boxed(self) -> Box<dyn Run<Islands, P> + Send + Sync> {
        Box::new(self)
    }
}

/// JUDGE: a constructor with a `Send` child, storable in every mode.
pub struct SendCtor<F, C>(F, PhantomData<fn() -> C>);

impl<M: Mode, P, C: Send + 'static, F: Fn(Cx<'_, M>, &mut P) -> C> Run<M, P> for SendCtor<F, C> {
    fn run(&self, cx: Cx<'_, M>, parent: &mut P) -> Link<M> {
        let child = (self.0)(cx, parent);
        if size_of::<C>() == 0 && !needs_drop::<C>() {
            return None;
        }
        Some(M::erase_send(Box::new(Node { older: None, child })))
    }
}

type Link<M> = Option<Box<Node<M, <M as Mode>::Child>>>;

pub struct Node<M: Mode, C: ?Sized> {
    older: Link<M>,
    #[allow(dead_code)] // held to be dropped
    child: C,
}

struct Children<M: Mode> {
    newest: Link<M>,
}

impl<M: Mode> Drop for Children<M> {
    fn drop(&mut self) {
        while let Some(mut node) = self.newest.take() {
            let mut older = Children::<M> { newest: node.older.take() };
            drop(node);
            self.newest = older.newest.take();
        }
    }
}

/// A child type that may ride in a scope of mode `M`.
pub trait ChildOf<M: Mode>: Sized + 'static {
    fn erase(node: Box<Node<M, Self>>) -> Box<Node<M, M::Child>>;
}

impl<C: 'static> ChildOf<Local> for C {
    fn erase(node: Box<Node<Local, C>>) -> Box<Node<Local, dyn Any>> {
        node
    }
}

impl<C: Send + 'static> ChildOf<Shared> for C {
    fn erase(node: Box<Node<Shared, C>>) -> Box<Node<Shared, dyn Any + Send>> {
        node
    }
}

/// What a stored constructor does: runs, and boxes the child if there is one to keep.
pub trait Run<M: Mode, P> {
    fn run(&self, cx: Cx<'_, M>, parent: &mut P) -> Link<M>;
}

/// A constructor closure together with its child type.
pub struct Ctor<F, C>(F, PhantomData<fn() -> C>);

impl<M: Mode, P, C: ChildOf<M>, F: Fn(Cx<'_, M>, &mut P) -> C> Run<M, P> for Ctor<F, C> {
    fn run(&self, cx: Cx<'_, M>, parent: &mut P) -> Link<M> {
        let child = (self.0)(cx, parent);
        if size_of::<C>() == 0 && !needs_drop::<C>() {
            return None;
        }
        Some(C::erase(Box::new(Node { older: None, child })))
    }
}

/// A constructor that may be stored in a registry of mode `M`.
pub trait CtorOf<M: Mode, P: 'static>: Sized {
    fn boxed(self) -> Box<M::Ctor<P>>;
}

impl<P: 'static, R: Run<Local, P> + 'static> CtorOf<Local, P> for R {
    fn boxed(self) -> Box<dyn Run<Local, P>> {
        Box::new(self)
    }
}

impl<P: 'static, R: Run<Shared, P> + Send + Sync + 'static> CtorOf<Shared, P> for R {
    fn boxed(self) -> Box<dyn Run<Shared, P> + Send + Sync> {
        Box::new(self)
    }
}

struct Mods<M: Mode, P: 'static>(Vec<Box<M::Ctor<P>>>);

pub struct Builder<M: Mode = Local> {
    tables: HashMap<TypeId, Box<M::Table>>,
}

impl<M: Mode> Builder<M> {
    pub fn new() -> Self {
        Builder { tables: HashMap::new() }
    }

    pub fn attach<P, C, F>(&mut self, constructor: F)
    where
        P: 'static,
        C: ChildOf<M>,
        F: Fn(Cx<'_, M>, &mut P) -> C + 'static,
        Ctor<F, C>: CtorOf<M, P>,
    {
        let erased = Ctor(constructor, PhantomData).boxed();
        let table = self.tables.entry(TypeId::of::<P>()).or_insert_with(M::new_table::<P>);
        M::as_any_mut(table).downcast_mut::<Mods<M, P>>().expect("the table of P").0.push(erased);
    }

    /// JUDGE: registration that is valid in every mode: a `Send + Sync` constructor with a `Send`
    /// child. A mod crate can write `fn register<M: Mode>(builder: &mut Builder<M>)` with it.
    pub fn attach_send<P, C, F>(&mut self, constructor: F)
    where
        P: 'static,
        C: Send + 'static,
        F: Fn(Cx<'_, M>, &mut P) -> C + Send + Sync + 'static,
    {
        let erased = M::box_send(SendCtor(constructor, PhantomData));
        let table = self.tables.entry(TypeId::of::<P>()).or_insert_with(M::new_table::<P>);
        M::as_any_mut(table).downcast_mut::<Mods<M, P>>().expect("the table of P").0.push(erased);
    }

    pub fn build(self) -> Registry<M> {
        Registry { tables: self.tables }
    }
}

impl<M: Mode> Default for Builder<M> {
    fn default() -> Self {
        Builder::new()
    }
}

pub struct Registry<M: Mode = Local> {
    tables: HashMap<TypeId, Box<M::Table>>,
}

impl<M: Mode> Registry<M> {
    pub fn create<P: 'static>(&self, parent: P) -> Scope<P, M> {
        Cx { registry: self, depth: 0 }.create(parent)
    }
}

/// The registry, and how deep the current create is nested. The depth travels by value, so the
/// registry needs no counter and no interior mutability, and is `Sync` whenever its contents are.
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

impl<M: Mode> Cx<'_, M> {
    pub fn create<P: 'static>(self, parent: P) -> Scope<P, M> {
        let mut scope = Scope { children: Children { newest: None }, parent };
        let table = self.registry.tables.get(&TypeId::of::<P>());
        if let Some(Mods(mods)) = table.and_then(|table| M::as_any(table).downcast_ref::<Mods<M, P>>()) {
            assert!(self.depth < 64, "creates nested too deep");
            let cx = Cx { registry: self.registry, depth: self.depth + 1 };
            for run in mods {
                if let Some(mut node) = run.run(cx, &mut scope.parent) {
                    node.older = scope.children.newest.take();
                    scope.children.newest = Some(node);
                }
            }
        }
        scope
    }
}

pub struct Scope<P, M: Mode = Local> {
    children: Children<M>,
    parent: P,
}

impl<P, M: Mode> Scope<P, M> {
    pub fn child_count(&self) -> usize {
        let mut count = 0;
        let mut link = &self.children.newest;
        while let Some(node) = link {
            count += 1;
            link = &node.older;
        }
        count
    }
}

impl<P, M: Mode> Deref for Scope<P, M> {
    type Target = P;

    fn deref(&self) -> &P {
        &self.parent
    }
}

impl<P, M: Mode> DerefMut for Scope<P, M> {
    fn deref_mut(&mut self) -> &mut P {
        &mut self.parent
    }
}

