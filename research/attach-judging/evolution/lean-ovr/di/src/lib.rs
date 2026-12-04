//! Research build `attach-lean-erased`: values that ride along with a parent and die with it.
//!
//! A *mod* of a parent type `P` is a constructor `Fn(Cx, &mut P) -> C`, registered by the crate
//! that owns the mod. Whenever a `P` is created through the registry, every mod of `P` runs, in
//! registration order. It may patch the parent through `&mut P`, and the value it returns, the
//! *child*, is kept next to the parent in a [`Scope<P>`] until the scope is dropped. The crate
//! that defines `P` knows nothing about its mods.
//!
//! ```
//! struct Window { title: String, dark: bool }
//! struct Logger(usize);
//!
//! let mut builder = di::Builder::new();
//! builder.attach(|_, window: &mut Window| window.dark = true); // a patch: nothing to keep
//! builder.attach(|_, window: &mut Window| Logger(window.title.len())); // a child
//! let registry = builder.build();
//!
//! let window = registry.create(Window { title: "main".to_string(), dark: false });
//! assert!(window.dark);
//! assert_eq!(window.child::<Logger>().map(|logger| logger.0), Some(4));
//! ```
//!
//! # What this build demonstrates
//!
//! The direction is the one of the 2015 proof of concept (`research/poc-2015`): a runtime registry
//! keyed by `TypeId`, and a scope that owns the parent and its type-erased children. This build
//! looks for the least cost per create that such a registry reaches without `unsafe`:
//!
//! - **Lookup**: one `HashMap` probe per create with an identity hasher (a `TypeId` already is a
//!   hash), then one downcast of the table found. A table holds the mods of `P` as
//!   `Fn(Cx, &mut P)`, so the parent itself is never downcast.
//! - **Children**: a singly linked chain of boxed nodes, one allocation per child and none for the
//!   scope, behind a 16-byte header. A child that is zero-sized and has no drop glue, such as the
//!   `()` of a mod that only patches, is not stored at all.
//! - **Phases**: a [`Builder`] registers, a [`Registry`] creates. A registry cannot change, so all
//!   the scopes it creates see the same mods.
//! - **Drop order**: children newest first, then the parent, also when a constructor panics.
//! - **Nesting**: a constructor may create other parents through its [`Cx`]. One that creates its
//!   own parent type without end panics at [`Builder::max_depth`] instead of overflowing the stack.
//!
//! What the scope's children are is invisible to the parent. A mod whose state must show in the
//! parent's behaviour therefore shares it between its child and the hooks it installs in the
//! parent, with `Rc`; the scenario's `mod-logger` and `mod-statusbar` do that.
//!
//! Single-threaded, synchronous and infallible on purpose: nothing here is `Send`, and nothing is
//! paid for threads, errors or futures.
//!
//! # Commands
//!
//! From the workspace root, `research/attach-lean-erased`:
//!
//! - `cargo +stable run -p app`: the editor scenario and its checks c1 to c11.
//! - `cargo +stable run -p app --bin must-not-compile`: uses the types reject, with the compiler
//!   output.
//! - `cargo +stable run --release -p measure`: allocations, bytes and time per create.
//! - `cargo +stable run --release -p measure --bin variants`: the alternatives this design was
//!   chosen from (lookup, child storage, form of a registered mod), measured side by side.
//!   For the timings of these two, run the built `target\release\measure.exe` and
//!   `variants.exe` themselves; the docs of `measure::launch` say why.
//! - `cargo +stable test -p di`: this crate's tests.
//! - `cargo +stable test -p sketch-threads`: a sketch outside step 1, this design with a
//!   thread-mode parameter.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId, type_name};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
use std::mem::{needs_drop, size_of};
use std::ops::{Deref, DerefMut};

/// A link of the chain a scope keeps its children in: one boxed node per child, newest first.
type Link = Option<Box<Node<dyn Any>>>;

struct Node<C: ?Sized> {
    /// The child attached before this one.
    older: Link,
    child: C,
}

/// The children of one scope. Dropping it drops them newest first.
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
    // Inlined into the code that drops a scope, so that a scope without children costs one test.
    #[inline]
    fn drop(&mut self) {
        if self.newest.is_some() {
            drop_newest_first(self);
        }
    }
}

/// Empties `children` in a loop. The drop glue of the nodes will not do: it would drop `older`
/// before `child`, the wrong order, and recurse once per child.
fn drop_newest_first(children: &mut Children) {
    while let Some(mut node) = children.newest.take() {
        // While this child is dropped, the older ones sit in a local `Children`. If the drop
        // panics, the unwind drops that local, which continues this loop, still newest first.
        let mut older = Children { newest: node.older.take() };
        drop(node);
        children.newest = older.newest.take();
    }
}

/// One registered mod of `P` in erased form: runs the constructor and boxes its child, or returns
/// `None` when there is nothing to keep.
type Mod<P> = Box<dyn Fn(Cx<'_>, &mut P) -> Link>;

/// The mods of `P` in registration order. Stored as `dyn Any` under `TypeId::of::<P>()`.
struct Mods<P>(Vec<Mod<P>>);

type Tables = HashMap<TypeId, Box<dyn Any>, BuildHasherDefault<IdHasher>>;

/// Passes the 64 bits that `TypeId` feeds to its hasher straight through: they are a hash already.
#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn write_u64(&mut self, id: u64) {
        self.0 = id;
    }

    // Not reached by `TypeId`, which hashes itself with a single `write_u64`.
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// The registration phase: collects mods, then turns into a [`Registry`].
pub struct Builder {
    tables: Tables,
    /// The `(parent, constructor)` type pairs registered so far.
    seen: HashSet<(TypeId, TypeId)>,
    max_depth: u32,
    /// JUDGE: where the mod registered under each key sits.
    keys: HashMap<TypeId, Keyed>,
    /// JUDGE: the keys the app disabled, with their names; applied by `build`.
    disabled: Vec<(TypeId, &'static str)>,
}

/// JUDGE: the place of a keyed mod, and a function that knows its table's type.
struct Keyed {
    parent: TypeId,
    index: usize,
    remove: fn(&mut dyn Any, &[usize]),
}

/// JUDGE: removes the mods at `indices` from a `Mods<P>` behind `dyn Any`.
fn remove_from<P: 'static>(table: &mut dyn Any, indices: &[usize]) {
    let mods = &mut table.downcast_mut::<Mods<P>>().expect("a table is stored under the TypeId of its parent type").0;
    let mut position = 0;
    mods.retain(|_| {
        let keep = !indices.contains(&position);
        position += 1;
        keep
    });
}

/// JUDGE: the erased form of a constructor (was inline in `attach`).
fn erase<P: 'static, C: 'static>(constructor: impl Fn(Cx<'_>, &mut P) -> C + 'static) -> Mod<P> {
    Box::new(move |cx, parent| {
        let child = constructor(cx, parent);
        if size_of::<C>() == 0 && !needs_drop::<C>() {
            return None;
        }
        Some(Box::new(Node { older: None, child }))
    })
}

impl Builder {
    pub fn new() -> Builder {
        Builder { tables: Tables::default(), seen: HashSet::new(), max_depth: 64, keys: HashMap::new(), disabled: Vec::new() }
    }

    /// Registers a mod of `P`.
    ///
    /// `constructor` runs for every `P` created through the registry, after the mods of `P`
    /// registered before it. It may change the parent, and create other parents through its
    /// [`Cx`]. Its result is the child: the parent's [`Scope`] keeps it, and drops it before the
    /// children attached earlier and before the parent. A result that is zero-sized and has no
    /// drop glue, such as `()`, is not kept; such a mod costs one indirect call per create.
    ///
    /// # Panics
    ///
    /// If this constructor type is already registered for `P`. Every closure expression and every
    /// function has a type of its own, so this catches a registration function that runs twice.
    /// It also rejects one closure expression registered repeatedly, in a loop for example, even
    /// when each time it captures different values.
    pub fn attach<P, C, F>(&mut self, constructor: F)
    where
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_>, &mut P) -> C + 'static,
    {
        self.push::<P, F>(erase(constructor));
    }

    /// JUDGE: the body of `attach`; returns the position of the mod in its table.
    fn push<P: 'static, F: 'static>(&mut self, erased: Mod<P>) -> usize {
        assert!(
            self.seen.insert((TypeId::of::<P>(), TypeId::of::<F>())),
            "di: `{}` is already registered as a mod of `{}`",
            type_name::<F>(),
            type_name::<P>(),
        );
        let mods = &mut self
            .tables
            .entry(TypeId::of::<P>())
            .or_insert_with(|| Box::new(Mods::<P>(Vec::new())))
            .downcast_mut::<Mods<P>>()
            .expect("a table is stored under the TypeId of its parent type")
            .0;
        mods.push(erased);
        mods.len() - 1
    }

    /// JUDGE: registers a mod under a key the app can name.
    pub fn attach_as<K, P, C, F>(&mut self, _key: K, constructor: F)
    where
        K: 'static,
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_>, &mut P) -> C + 'static,
    {
        let index = self.push::<P, F>(erase(constructor));
        let keyed = Keyed { parent: TypeId::of::<P>(), index, remove: remove_from::<P> };
        assert!(self.keys.insert(TypeId::of::<K>(), keyed).is_none(), "di: the key `{}` is used twice", type_name::<K>());
    }

    /// JUDGE: the mod registered under `K` will not run. May be called before or after the
    /// registration; `build` reports keys that nothing used.
    pub fn disable<K: 'static>(&mut self, _key: K) {
        self.disabled.push((TypeId::of::<K>(), type_name::<K>()));
    }

    /// JUDGE: puts another constructor in the place of the mod registered under `K`, keeping its
    /// position in the order.
    pub fn replace<K, P, C, F>(&mut self, _key: K, constructor: F)
    where
        K: 'static,
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_>, &mut P) -> C + 'static,
    {
        let Some(keyed) = self.keys.get(&TypeId::of::<K>()) else {
            panic!("di: nothing is registered under the key `{}`", type_name::<K>());
        };
        assert!(keyed.parent == TypeId::of::<P>(), "di: `{}` is not a mod of `{}`", type_name::<K>(), type_name::<P>());
        let mods = self.tables.get_mut(&keyed.parent).and_then(|table| table.downcast_mut::<Mods<P>>());
        mods.expect("a keyed mod has a table").0[keyed.index] = erase(constructor);
    }

    /// Sets how many creates may be nested inside each other (a mod that creates a parent, whose
    /// mod creates a parent, and so on) before [`Cx::create`] panics. The default is 64.
    pub fn max_depth(&mut self, creates: u32) {
        self.max_depth = creates;
    }

    /// Ends the registration phase.
    pub fn build(mut self) -> Registry {
        // JUDGE: apply the disables, per parent type, and report the keys that nothing used.
        let mut removals: HashMap<TypeId, (fn(&mut dyn Any, &[usize]), Vec<usize>)> = HashMap::new();
        let mut unknown = Vec::new();
        for (key, name) in &self.disabled {
            match self.keys.get(key) {
                Some(keyed) => removals.entry(keyed.parent).or_insert((keyed.remove, Vec::new())).1.push(keyed.index),
                None => unknown.push(*name),
            }
        }
        unknown.sort_unstable();
        assert!(unknown.is_empty(), "di: disabled, but never registered: {unknown:?}");
        for (parent, (remove, indices)) in removals {
            remove(&mut **self.tables.get_mut(&parent).expect("a keyed mod has a table"), &indices);
        }
        Registry { tables: self.tables, max_depth: self.max_depth }
    }
}

impl Default for Builder {
    fn default() -> Builder {
        Builder::new()
    }
}

/// The create phase: the mods of every parent type, fixed.
pub struct Registry {
    tables: Tables,
    max_depth: u32,
}

impl Registry {
    /// The context of a create that is not nested in another one.
    pub fn cx(&self) -> Cx<'_> {
        Cx { registry: self, depth: 0 }
    }

    /// Creates the scope of `parent`. Short for `self.cx().create(parent)`.
    pub fn create<P: 'static>(&self, parent: P) -> Scope<P> {
        self.cx().create(parent)
    }
}

/// What a constructor gets besides its parent: the registry to create other parents with, and how
/// deep the current create is nested in other creates.
#[derive(Clone, Copy)]
pub struct Cx<'r> {
    registry: &'r Registry,
    depth: u32,
}

impl Cx<'_> {
    /// Runs every mod of `P` on `parent`, in registration order, and returns the parent together
    /// with the children the mods produced.
    ///
    /// If a constructor panics, the children built so far are dropped newest first, then the
    /// parent, and the panic continues. The registry keeps no state about creates in progress, so
    /// it stays usable.
    ///
    /// # Panics
    ///
    /// If `P` has mods and this create is already nested in [`Builder::max_depth`] other creates.
    /// That is where a mod that creates its own parent type again, without an end, arrives.
    pub fn create<P: 'static>(self, parent: P) -> Scope<P> {
        let mut scope = Scope { children: Children { newest: None }, parent };
        // The table stored under the id of `P` is a `Mods<P>`, so this downcast always succeeds.
        let table = self.registry.tables.get(&TypeId::of::<P>()).and_then(|table| table.downcast_ref::<Mods<P>>());
        if let Some(Mods(mods)) = table {
            if self.depth >= self.registry.max_depth {
                too_deep::<P>(self.depth);
            }
            let cx = Cx { registry: self.registry, depth: self.depth + 1 };
            for run in mods {
                // The scope owns each child as soon as it exists, so a panic in a later
                // constructor unwinds through the scope's ordinary drop.
                if let Some(node) = run(cx, &mut scope.parent) {
                    scope.children.push(node);
                }
            }
        }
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

/// A parent together with the children its mods attached to it.
///
/// Dereferences to the parent. Dropping the scope drops the children, newest first, and then the
/// parent.
pub struct Scope<P> {
    // Field order is drop order: the children go before the parent.
    children: Children,
    parent: P,
}

impl<P> Scope<P> {
    /// Drops the children, newest first, and returns the parent as the mods left it: what they
    /// changed in the parent stays changed.
    pub fn into_parent(self) -> P {
        let Scope { children, parent } = self;
        drop(children);
        parent
    }

    /// The child of type `C`, if a mod attached one; the one attached last if there are several.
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

    /// Mutable access to the child [`child`](Scope::child) finds.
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

    /// How many children this scope holds.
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


