//! JUDGE: attach-lean-erased's di with the builder's own extension proposal applied:
//! an error type parameter with a default (`Builder<E = !>`), `try_attach`, `try_create`, and a
//! separate erased path for async constructors (`attach_async`, `create_async`).
//! Lines marked JUDGE are new or changed; the rest is di/src/lib.rs with its docs removed.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId, type_name};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
use std::marker::PhantomData; // JUDGE
use std::mem::{needs_drop, size_of};
use std::ops::{Deref, DerefMut};
use std::pin::Pin; // JUDGE

type Link = Option<Box<Node<dyn Any>>>;

struct Node<C: ?Sized> {
    older: Link,
    child: C,
}

struct Children {
    newest: Link,
}

impl Children {
    #[inline]
    fn push(&mut self, mut node: Box<Node<dyn Any>>) {
        node.older = self.newest.take();
        self.newest = Some(node);
    }
}

impl Drop for Children {
    #[inline]
    fn drop(&mut self) {
        if self.newest.is_some() {
            drop_newest_first(self);
        }
    }
}

fn drop_newest_first(children: &mut Children) {
    while let Some(mut node) = children.newest.take() {
        let mut older = Children { newest: node.older.take() };
        drop(node);
        children.newest = older.newest.take();
    }
}

// JUDGE: boxes a child unless there is nothing to keep (shared by the three kinds of mod).
fn link<C: 'static>(child: C) -> Link {
    if size_of::<C>() == 0 && !needs_drop::<C>() {
        return None;
    }
    Some(Box::new(Node { older: None, child }))
}

// JUDGE: a registered mod is now one of two erased forms. A sync mod returns `Result<Link, E>`;
// with `E = !` that is the size of `Link` and has no error branch.
type SyncMod<P, E> = Box<dyn Fn(Cx<'_, E>, &mut P) -> Result<Link, E>>;

// JUDGE: an erased async constructor. Not a `dyn Fn`: the future borrows the constructor itself,
// which an `Fn` return type cannot name.
trait AsyncRun<P, E> {
    fn run<'a>(&'a self, cx: Cx<'a, E>, parent: &'a mut P) -> Pin<Box<dyn Future<Output = Result<Link, E>> + 'a>>;
}

struct AsyncCtor<F, C>(F, PhantomData<fn() -> C>);

impl<P, E, C, F> AsyncRun<P, E> for AsyncCtor<F, C>
where
    C: 'static,
    F: for<'a> AsyncFn(Cx<'a, E>, &'a mut P) -> C,
{
    fn run<'a>(&'a self, cx: Cx<'a, E>, parent: &'a mut P) -> Pin<Box<dyn Future<Output = Result<Link, E>> + 'a>> {
        Box::pin(async move { Ok(link((self.0)(cx, parent).await)) })
    }
}

enum Mod<P, E> {
    Sync(SyncMod<P, E>),
    Async(Box<dyn AsyncRun<P, E>>),
}

struct Mods<P, E> {
    mods: Vec<Mod<P, E>>,
    /// JUDGE: whether any of them is async; a sync create of such a parent is refused.
    has_async: bool,
}

type Tables = HashMap<TypeId, Box<dyn Any>, BuildHasherDefault<IdHasher>>;

#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn write_u64(&mut self, id: u64) {
        self.0 = id;
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

// JUDGE: the error type parameter, defaulted to never.
pub struct Builder<E = !> {
    tables: Tables,
    seen: HashSet<(TypeId, TypeId)>,
    max_depth: u32,
    error: PhantomData<fn() -> E>,
}

impl Builder {
    /// A builder whose constructors cannot fail.
    pub fn new() -> Builder {
        Builder::fallible()
    }
}

impl<E: 'static> Builder<E> {
    // JUDGE
    pub fn fallible() -> Builder<E> {
        Builder { tables: Tables::default(), seen: HashSet::new(), max_depth: 64, error: PhantomData }
    }

    fn add<P: 'static, F: 'static>(&mut self, erased: Mod<P, E>) {
        assert!(
            self.seen.insert((TypeId::of::<P>(), TypeId::of::<F>())),
            "di: `{}` is already registered as a mod of `{}`",
            type_name::<F>(),
            type_name::<P>(),
        );
        let table = self
            .tables
            .entry(TypeId::of::<P>())
            .or_insert_with(|| Box::new(Mods::<P, E> { mods: Vec::new(), has_async: false }))
            .downcast_mut::<Mods<P, E>>()
            .expect("a table is stored under the TypeId of its parent type");
        table.has_async |= matches!(erased, Mod::Async(_));
        table.mods.push(erased);
    }

    /// Unchanged for its callers: an infallible, synchronous constructor.
    pub fn attach<P, C, F>(&mut self, constructor: F)
    where
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_, E>, &mut P) -> C + 'static,
    {
        self.add::<P, F>(Mod::Sync(Box::new(move |cx, parent| Ok(link(constructor(cx, parent))))));
    }

    // JUDGE: a constructor that may fail with its own error type.
    pub fn try_attach<P, C, X, F>(&mut self, constructor: F)
    where
        P: 'static,
        C: 'static,
        E: From<X>,
        F: Fn(Cx<'_, E>, &mut P) -> Result<C, X> + 'static,
    {
        self.add::<P, F>(Mod::Sync(Box::new(move |cx, parent| Ok(link(constructor(cx, parent)?)))));
    }

    // JUDGE: an async constructor: one boxed future per call.
    pub fn attach_async<P, C, F>(&mut self, constructor: F)
    where
        P: 'static,
        C: 'static,
        F: for<'a> AsyncFn(Cx<'a, E>, &'a mut P) -> C + 'static,
    {
        self.add::<P, F>(Mod::Async(Box::new(AsyncCtor(constructor, PhantomData))));
    }

    pub fn max_depth(&mut self, creates: u32) {
        self.max_depth = creates;
    }

    pub fn build(self) -> Registry<E> {
        Registry { tables: self.tables, max_depth: self.max_depth, error: PhantomData }
    }
}

impl Default for Builder {
    fn default() -> Builder {
        Builder::new()
    }
}

pub struct Registry<E = !> {
    tables: Tables,
    max_depth: u32,
    error: PhantomData<fn() -> E>,
}

impl<E: 'static> Registry<E> {
    pub fn cx(&self) -> Cx<'_, E> {
        Cx { registry: self, depth: 0 }
    }

    // JUDGE
    pub fn try_create<P: 'static>(&self, parent: P) -> Result<Scope<P>, E> {
        self.cx().try_create(parent)
    }
}

impl Registry {
    /// Unchanged for its callers.
    pub fn create<P: 'static>(&self, parent: P) -> Scope<P> {
        self.cx().create(parent)
    }
}

pub struct Cx<'r, E = !> {
    registry: &'r Registry<E>,
    depth: u32,
}

impl<E> Clone for Cx<'_, E> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<E> Copy for Cx<'_, E> {}

impl<E: 'static> Cx<'_, E> {
    fn table<P: 'static>(&self) -> Option<&Mods<P, E>> {
        self.registry.tables.get(&TypeId::of::<P>()).and_then(|table| table.downcast_ref::<Mods<P, E>>())
    }

    // JUDGE: the create of step 1 with `?` on each constructor. The scope is a local, so an early
    // return drops the children newest first and then the parent: the path a panic already takes.
    pub fn try_create<P: 'static>(self, parent: P) -> Result<Scope<P>, E> {
        let mut scope = Scope { children: Children { newest: None }, parent };
        if let Some(table) = self.table::<P>() {
            if self.depth >= self.registry.max_depth {
                too_deep::<P>(self.depth);
            }
            if table.has_async {
                needs_async::<P>();
            }
            let cx = Cx { registry: self.registry, depth: self.depth + 1 };
            for run in &table.mods {
                let Mod::Sync(run) = run else { unreachable!() };
                if let Some(node) = run(cx, &mut scope.parent)? {
                    scope.children.push(node);
                }
            }
        }
        Ok(scope)
    }

    // JUDGE: awaits the async mods in order and calls the sync ones directly.
    pub async fn create_async<P: 'static>(self, parent: P) -> Result<Scope<P>, E> {
        let mut scope = Scope { children: Children { newest: None }, parent };
        if let Some(table) = self.table::<P>() {
            if self.depth >= self.registry.max_depth {
                too_deep::<P>(self.depth);
            }
            let cx = Cx { registry: self.registry, depth: self.depth + 1 };
            for run in &table.mods {
                let node = match run {
                    Mod::Sync(run) => run(cx, &mut scope.parent)?,
                    Mod::Async(run) => run.run(cx, &mut scope.parent).await?,
                };
                if let Some(node) = node {
                    scope.children.push(node);
                }
            }
        }
        Ok(scope)
    }
}

impl Cx<'_> {
    /// Unchanged for its callers: with `E = !` the result has no error value.
    pub fn create<P: 'static>(self, parent: P) -> Scope<P> {
        let Ok(scope) = self.try_create(parent);
        scope
    }
}

#[cold]
#[inline(never)]
fn too_deep<P>(depth: u32) -> ! {
    panic!(
        "di: creating `{}` inside {depth} nested creates, the limit set by Builder::max_depth; \
         a mod that creates its own parent type again never finishes",
        type_name::<P>(),
    )
}

// JUDGE
#[cold]
#[inline(never)]
fn needs_async<P>() -> ! {
    panic!("di: `{}` has an async mod; create it with `create_async`", type_name::<P>())
}

pub struct Scope<P> {
    children: Children,
    parent: P,
}

impl<P> Scope<P> {
    pub fn into_parent(self) -> P {
        let Scope { children, parent } = self;
        drop(children);
        parent
    }

    pub fn child<C: 'static>(&self) -> Option<&C> {
        let mut link = &self.children.newest;
        while let Some(node) = link {
            if let Some(child) = node.child.downcast_ref::<C>() {
                return Some(child);
            }
            link = &node.older;
        }
        None
    }

    pub fn child_mut<C: 'static>(&mut self) -> Option<&mut C> {
        let mut link = &mut self.children.newest;
        while let Some(node) = link {
            if node.child.is::<C>() {
                return node.child.downcast_mut::<C>();
            }
            link = &mut node.older;
        }
        None
    }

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

impl<P: fmt::Debug> fmt::Debug for Scope<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scope").field("parent", &self.parent).field("children", &self.child_count()).finish()
    }
}
