// EVO: a patched copy of research/attach/di/src/lib.rs for the evolution probes (see ../../Cargo.toml).
// The change: the app can disable or replace one mod (`Attached::key`, `Builder::disable`,
// `Builder::disable_child`, `Builder::replace`). A hook is tied to its mod by an id until `build`,
// which assigns the slots. Search for `EVO`. The docs below are the original's.
//! Values that are created because their parent is created, ride along with it and die with it.
//!
//! A *mod* of a parent type `P` is a constructor `Fn(Cx, &mut P) -> C`, registered by the crate
//! that owns the mod. Whenever a `P` is created through the registry, every mod of `P` runs, in
//! registration order. It may patch the parent through `&mut P`. What it returns, the *child*,
//! is kept next to the parent in a [`Scope<P>`] until the scope is dropped; a mod that returns
//! `()` is a pure patch and leaves nothing behind. The crate that defines `P` knows nothing about
//! its mods, and `P` holds nothing of them.
//!
//! Behaviour that needs the parent and a mod's state at once goes through *events*. A crate
//! declares an event, a marker type that names the parent type and the arguments, and emits it
//! on the scope. A mod registers hooks for it next to its constructor. The scope owns the parent
//! and the child, so it lends both to the hook: a stateful mod is a plain struct.
//!
//! ```
//! use di::{Builder, Cx, Event, EventMut, Scope};
//!
//! // The base crate: plain data, two events, and the behaviour on the scope.
//! struct Window { title: String, size: (u32, u32), dark: bool }
//!
//! struct Resized;
//! impl EventMut for Resized {
//!     type Parent = Window;
//!     type Args<'a> = (u32, u32);
//! }
//!
//! struct Render;
//! impl Event for Render {
//!     type Parent = Window;
//!     type Args<'a> = &'a mut String;
//! }
//!
//! fn resize(window: &mut Scope<Window>, cx: Cx<'_>, width: u32, height: u32) {
//!     window.size = (width, height);
//!     window.emit_mut::<Resized>(cx, &mut (width, height));
//! }
//!
//! fn render(window: &Scope<Window>, cx: Cx<'_>) -> String {
//!     let mut out = format!("{} {}x{}", window.title, window.size.0, window.size.1);
//!     window.emit::<Render>(cx, &mut &mut out);
//!     out
//! }
//!
//! // A mod crate: a patch, and a child with two hooks.
//! struct Logger { resizes: u32 }
//!
//! let mut builder = Builder::new();
//! builder.attach(|_, window: &mut Window| window.dark = true);
//! builder
//!     .attach(|_, _: &mut Window| Logger { resizes: 0 })
//!     .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
//!     .on::<Render>(|_, _, logger, out| out.push_str(&format!(" resizes={}", logger.resizes)));
//!
//! // The main crate: lock the registry, then create through it.
//! let registry = builder.build();
//! let cx = registry.cx();
//! let mut window = cx.create(Window { title: "main".to_string(), size: (800, 600), dark: false });
//! assert!(window.dark);
//! resize(&mut window, cx, 640, 480);
//! assert_eq!(render(&window, cx), "main 640x480 resizes=1");
//! assert_eq!(window.child::<Logger>().map(|logger| logger.resizes), Some(1));
//! ```
//!
//! # Phases
//!
//! A [`Builder`] registers; [`Builder::build`] turns it into a [`Registry`], which has no method
//! that registers and no interior mutability. A `Registry` is a plain value: the app keeps it in
//! a local, in an `Rc`, or leaks it for a `&'static Registry`, as it likes. Neither a [`Scope`]
//! nor anything else here holds a pointer to it. Whoever creates or emits passes a [`Cx`], a
//! `Copy` pair of `&Registry` and the nesting depth.
//!
//! Everything is single-threaded. Constructors, hooks and children are stored without `Send` or
//! `Sync` bounds and there is no `unsafe impl`, so a `Registry`, a `Cx` and a `Scope` stay on
//! the thread they were made on. Any number of scopes on that thread, nested or not, share one
//! registry.
//!
//! # Guarantees
//!
//! - **Order.** The mods of a parent type run in registration order. The hooks of an event run
//!   in registration order. Children are dropped newest first, and the parent after them.
//! - **One child per type.** A parent type has at most one child of a given type, which is what
//!   makes [`Scope::child`] unambiguous. A second [`Builder::attach`] of the same parent and
//!   child type panics where it is called, and the message names both call sites. Pure patches
//!   have no identity: every `attach` that returns `()` adds one.
//! - **A panic in a constructor** drops the children built so far, newest first, then the
//!   parent, and continues. The registry keeps no state about creates in progress, so it stays
//!   usable.
//! - **A panic in a child's destructor** does not disturb the order: the older children are
//!   still dropped newest first, then the parent, while the panic unwinds. If a second
//!   destructor panics during that unwind the process aborts, as it does anywhere in Rust.
//! - **A panic in a hook** ends the emit: the hooks after it do not run. Nothing of `di` is left
//!   in a state that needs repair, and the scope stays usable.
//! - **No recursion per child.** Creating, emitting on, searching and dropping a scope are
//!   loops: they take the same stack for ten thousand children as for one.
//! - **Nesting is bounded.** A constructor or hook may create and use other scopes through its
//!   `Cx`. Each create of a type that has mods, and each emit of an event that has hooks, nests
//!   one level; at [`Builder::max_depth`] levels (64 unless set) the next one panics with a
//!   message that names the type, instead of overflowing the stack.
//! - **Checked at compile time:** registering after [`Builder::build`]; a hook for an event of
//!   another parent type; emitting an event on a scope of another parent type; mutating the
//!   parent or the child in a hook of a shared event; emitting an exclusive event through
//!   `&Scope`. A hook gets the parent and its own child but never the scope, so it cannot emit
//!   on the scope that is calling it.
//!
//! # Not checked
//!
//! - **The depth guard counts along a `Cx`.** A constructor that gets hold of the `Registry`
//!   itself (through a handle it captured or a thread-local) and starts again from
//!   [`Registry::cx`] restarts the count, and a cycle built that way overflows the stack.
//!   Constructors and hooks are meant to use the `Cx` they are given.
//! - **Stack per level.** A nested create holds the parent by value on the stack, so the depth
//!   limit protects only parents of moderate size: [`Builder::max_depth`] has the measured
//!   amounts.
//! - **Which registry a scope came from.** [`Scope::emit`] takes the hooks from the registry of
//!   the `Cx` it is given. With the `Cx` of another registry it panics as soon as a hook's child
//!   is not where that registry attaches it; if both registries attach the same child types in
//!   the same order, the other registry's hooks run.
//! - **What is done to the parent through `DerefMut`.** `*scope = other_parent` replaces the
//!   parent under children that were built for the old one, and a write to a public field of the
//!   parent emits nothing.
//! - **Registrations nothing uses.** A mod of a type that is never created through the registry
//!   (a mod of `Scope<X>` where `X` was meant is one), a hook for an event nobody emits and a
//!   registration function that was never called are all accepted and do nothing. A
//!   registration function that runs twice applies its pure patches twice.
//!
//! # Costs
//!
//! Counted and timed by the `measure` crate of this build: release profile, x86-64 Windows, one
//! pinned core on which an allocation plus its free takes 20 ns. Counts and sizes are exact.
//! Times are the fastest of 7 runs of a million iterations, for rows that allocate in the
//! fastest of three states of the system heap. The ranges are over five executables of this
//! source that differ only in where the linker placed the code. While this build was made, now
//! and then an executable or a process was 10 to 17% slower in one row for reasons that are not
//! in the source (the docs of `measure --bin layouts` say what was seen). Read the times as
//! ratios.
//!
//! - **A scope** is the parent plus 16 bytes. It allocates nothing itself.
//! - **Creating a parent whose type has no mods:** one lookup by `TypeId` that misses, in the
//!   code of the caller; no allocation; 3 ns on top of moving and dropping the parent.
//! - **A patch:** the lookup hits, then one indirect call; 5.5 ns more for the first mod of a
//!   type. Nothing is stored.
//! - **A child:** its constructor and one allocation, which holds the child and the link to the
//!   next one (16 bytes). That also holds for a zero-sized child. A window with one child of 16
//!   bytes takes 38 to 40 ns to create and drop, the bare window 10 ns.
//! - **The editor scenario** (a window with a patch, a child, and a child that is a scope with a
//!   child of its own): 5 allocations and 229 bytes, of which 2 and 101 are what the mods would
//!   allocate without `di`; 135 to 140 ns against 61 to 62 ns written by hand, 2.2 to 2.3 times.
//!   The difference is three allocations and about 16 ns.
//! - **An emit:** one lookup by `TypeId` and one checked downcast to find the event's hooks;
//!   then per hook two indirect calls (the hook, and the type check of its child) and a step
//!   along the chain of children for every child between the previous hook's and its own. An
//!   event without hooks costs the lookup, which misses: 1 ns. With one hook 5.6 ns, with three
//!   11.3 ns. In the scenario one resize plus one rendering, two emits and three hooks, take 16
//!   to 17 ns more than the same written by hand.
//! - **[`Scope::child`]:** a walk along the chain with one checked downcast per child passed:
//!   1.2 ns for the first child, 2.2 ns for the second.
//! - **Dropping a scope with children:** one pass that turns the chain around, then one that
//!   drops: 0.2 to 1 ns per child on top of dropping the children themselves.
//! - **Registering** the scenario's four mods and locking: 14 allocations, 1064 bytes, once.
//!
//! # Commands
//!
//! From the workspace root, `research/attach`:
//!
//! - `cargo +stable run -p app`: the editor scenario and the checks c1 to c11 and r1 to r7. Run
//!   it with `--release` as well: r2 and r7 report on the profile they run in.
//! - `cargo +stable build --release -p measure`, then `target\release\measure.exe`: allocations,
//!   bytes and time of the scenario (the docs of `measure::launch` say why the executable is
//!   started directly).
//! - `target\release\variants.exe`, built by the same command: the alternatives to the chain,
//!   the drop loop, the hook tables and the dispatch, side by side.
//! - `cargo +stable run --release -p measure --bin layouts`: the scenario's measurements for the
//!   same source linked at different addresses.
//! - `cargo +stable test -p di`: this crate's tests.
//! - `cargo +stable tree -p editor-core --edges normal`: the base crate depends on `di` alone.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId, type_name};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::panic::Location;

/// An event whose hooks get shared access to the parent and to their own child.
///
/// The event type is a marker: it is never constructed, it names the parent type whose scopes
/// emit it and the arguments every hook receives. Any crate can define an event for any parent
/// type. Emitted with [`Scope::emit`], through `&Scope`.
pub trait Event: 'static {
    /// The parent type whose scopes emit this event.
    type Parent: 'static;
    /// What the emitter passes to the hooks. Every hook gets it as `&mut`, one after the other,
    /// so the arguments can lend a buffer to write to (`&'a mut String`) or collect results.
    type Args<'a>;
}

/// An event whose hooks get exclusive access to the parent and to their own child.
///
/// Like [`Event`], but emitted with [`Scope::emit_mut`], which needs `&mut Scope`.
pub trait EventMut: 'static {
    /// The parent type whose scopes emit this event.
    type Parent: 'static;
    /// What the emitter passes to the hooks, as `&mut`, one after the other.
    type Args<'a>;
}

/// The registration phase: collects mods and hooks, then turns into a [`Registry`].
pub struct Builder {
    tables: Tables,
    /// Where each `(parent, child)` type pair was attached, to reject a second one and name both,
    /// and (EVO) the id of the mod that attached it.
    attached: HashMap<(TypeId, TypeId), (&'static Location<'static>, u32)>,
    max_depth: u32,
    /// EVO: the id of the next registration. Mods and childless hooks are numbered in the order
    /// they register; the id is what a key names and what ties a hook to its mod until `build`.
    next_id: u32,
    /// EVO: the mod registered under each key type.
    keys: HashMap<TypeId, u32>,
    /// EVO: what the app disabled, by key type or by `(parent, child)` type pair; applied by `build`.
    disabled: Vec<(Disabled, String)>,
    /// EVO: one function per table that applies an [`Edit`] to it. A table is stored as `dyn Any`,
    /// so only a function made when the table was created knows its type.
    edits: Vec<fn(&mut Tables, &mut Edit<'_>)>,
}

/// EVO: how the app named a mod to disable.
enum Disabled {
    Key(TypeId),
    Child(TypeId, TypeId),
}

/// EVO: a change to the tables that does not know their types.
enum Edit<'a> {
    /// Drop the hooks of this mod: it is being replaced.
    DropHooksOf(u32),
    /// Locking, first round: drop the disabled mods and number the children that remain.
    Mods(&'a mut Plan),
    /// Locking, second round: drop the hooks of disabled mods, put every hook where its mod is in
    /// the order, and give it the slot of its mod's child.
    Hooks(&'a Plan),
}

/// EVO: what `build` knows about the mods when it locks the tables.
#[derive(Default)]
struct Plan {
    /// The ids of the mods the app disabled.
    removed: HashSet<u32>,
    /// The slot of the child of every remaining mod that keeps one.
    slots: HashMap<u32, u32>,
}

/// EVO: a table that `build` can lock without knowing its type.
trait Table: Default + 'static {
    fn edit(&mut self, edit: &mut Edit<'_>);
}

/// EVO: applies `edit` to the table of type `T`.
fn edit_table<T: Table>(tables: &mut Tables, edit: &mut Edit<'_>) {
    if let Some(table) = tables.get_mut(&TypeId::of::<T>()).and_then(|table| table.downcast_mut::<T>()) {
        table.edit(edit);
    }
}

impl Builder {
    /// A builder without registrations, with the default depth limit.
    pub fn new() -> Builder {
        Builder {
            tables: Tables::default(),
            attached: HashMap::new(),
            max_depth: 64,
            next_id: 0,
            keys: HashMap::new(),
            disabled: Vec::new(),
            edits: Vec::new(),
        }
    }

    /// Registers a mod of `P`.
    ///
    /// `constructor` runs for every `P` created through the registry, after the mods of `P`
    /// registered before it. It may change the parent, and create other parents through its
    /// [`Cx`]. What it returns is the child: the parent's [`Scope`] keeps it, lends it to the
    /// hooks registered on the returned [`Attached`], and drops it before the children attached
    /// earlier and before the parent.
    ///
    /// A constructor that returns `()` is a pure patch: nothing is kept, and it costs one
    /// indirect call per create. Any other child type is kept, a zero-sized one too.
    ///
    /// The parent type has to be written once, usually on the closure's parameter:
    /// `builder.attach(|cx, window: &mut Window| ..)`.
    ///
    /// # Panics
    ///
    /// If a child of type `C` is already attached to `P`. The panic is reported at the caller,
    /// and its message names the place of the first registration and of this one.
    #[track_caller]
    pub fn attach<P, C, F>(&mut self, constructor: F) -> Attached<'_, P, C>
    where
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_>, &mut P) -> C + 'static,
    {
        let child = if is_unit::<C>() { None } else { Some((TypeId::of::<C>(), type_name::<C>())) };
        let id = self.push_mod(child, erase(constructor));
        Attached { builder: self, id, types: PhantomData }
    }

    /// EVO: the mod registered under the key `K` will not run: its constructor is not called,
    /// its child is not created and its hooks are not run. May be called before or after the
    /// mod registers; [`Builder::build`] reports keys that nothing registered under.
    pub fn disable<K: 'static>(&mut self) {
        self.disabled.push((Disabled::Key(TypeId::of::<K>()), format!("key `{}`", type_name::<K>())));
    }

    /// EVO: the mod that attaches a `C` to `P` will not run. A mod with a child has this identity
    /// without publishing a key: a parent type has one child of a type.
    pub fn disable_child<P: 'static, C: 'static>(&mut self) {
        let named = format!("`{}` attached to `{}`", type_name::<C>(), type_name::<P>());
        self.disabled.push((Disabled::Child(TypeId::of::<P>(), TypeId::of::<C>()), named));
    }

    /// EVO: puts another constructor in the place of the mod registered under `K`. The mod keeps
    /// its position among the mods of `P`. The hooks registered with it are dropped; the hooks
    /// registered on the returned handle run where the replaced mod's hooks ran.
    ///
    /// # Panics
    ///
    /// If nothing is registered under `K`, if that mod is not a mod of `P`, or if another mod
    /// already attaches a `C` to `P`.
    #[track_caller]
    pub fn replace<K, P, C, F>(&mut self, constructor: F) -> Attached<'_, P, C>
    where
        K: 'static,
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_>, &mut P) -> C + 'static,
    {
        let Some(&id) = self.keys.get(&TypeId::of::<K>()) else {
            panic!("di: nothing is registered under the key `{}`", type_name::<K>())
        };
        for edit in &self.edits {
            edit(&mut self.tables, &mut Edit::DropHooksOf(id));
        }
        self.attached.retain(|_, (_, owner)| *owner != id);
        if !is_unit::<C>() {
            let here = Location::caller();
            match self.attached.entry((TypeId::of::<P>(), TypeId::of::<C>())) {
                Entry::Occupied(first) => already_attached(type_name::<C>(), type_name::<P>(), first.get().0, here),
                Entry::Vacant(free) => free.insert((here, id)),
            };
        }
        let mods = self.table_mut::<Mods<P>>();
        let Some(index) = mods.ids.iter().position(|(owner, _)| *owner == id) else {
            panic!("di: the key `{}` is not a mod of `{}`", type_name::<K>(), type_name::<P>())
        };
        mods.run[index] = erase(constructor);
        mods.ids[index].1 = !is_unit::<C>();
        Attached { builder: self, id, types: PhantomData }
    }

    /// The part of [`Builder::attach`] that is the same for every child type and constructor of
    /// one parent type, kept out of line so that it is compiled once per parent type. `child` is
    /// the type the mod keeps, if it keeps one; returns the id of the mod.
    #[inline(never)]
    #[track_caller]
    fn push_mod<P: 'static>(&mut self, child: Option<(TypeId, &'static str)>, run: Mod<P>) -> u32 {
        let id = self.next_id();
        if let Some((child, name)) = child {
            let here = Location::caller();
            // The first registration stays the one on record, also for a caller that catches
            // the panic and goes on.
            match self.attached.entry((TypeId::of::<P>(), child)) {
                Entry::Occupied(first) => already_attached(name, type_name::<P>(), first.get().0, here),
                Entry::Vacant(free) => free.insert((here, id)),
            };
        }
        let mods = self.table_mut::<Mods<P>>();
        mods.run.push(run);
        mods.ids.push((id, child.is_some()));
        id
    }

    /// EVO: the id of the registration that is being made.
    fn next_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }

    /// Registers a hook for the shared event `E` that has no child of its own: whenever a scope
    /// of `E::Parent` emits `E`, `hook` gets the parent and the arguments. For a hook that also
    /// gets its mod's child, see [`Attached::on`].
    pub fn on<E: Event>(&mut self, hook: impl Fn(Cx<'_>, &E::Parent, &mut E::Args<'_>) + 'static) {
        let call =
            Box::new(move |cx: Cx<'_>, parent: &E::Parent, _: &dyn Any, args: &mut E::Args<'_>| hook(cx, parent, args));
        let id = self.next_id();
        self.table_mut::<SharedHooks<E>>().push(id, call);
    }

    /// Registers a hook for the exclusive event `E` that has no child of its own. For a hook
    /// that also gets its mod's child, see [`Attached::on_mut`].
    pub fn on_mut<E: EventMut>(&mut self, hook: impl Fn(Cx<'_>, &mut E::Parent, &mut E::Args<'_>) + 'static) {
        let call = Box::new(move |cx: Cx<'_>, parent: &mut E::Parent, _: &mut dyn Any, args: &mut E::Args<'_>| {
            hook(cx, parent, args)
        });
        let id = self.next_id();
        self.table_mut::<ExclusiveHooks<E>>().push(id, call);
    }

    /// Sets how many creates and emits may be nested inside each other (a mod that creates a
    /// parent, whose mod creates a parent, and so on) before the next one panics. The default
    /// is 64.
    ///
    /// The limit turns a cycle into a panic. It does not bound the stack by itself: every level
    /// of nested creates holds the parent by value, as the argument of [`Cx::create`] and as its
    /// result. Measured on x86-64 Windows by check r7 of the `app` crate, one level takes
    ///
    /// - in a release build about 2 times the size of the parent plus 0.5 KiB,
    /// - in an unoptimized build up to 6 times the size of the parent plus 1.5 KiB.
    ///
    /// On a 1 MiB stack the default limit is therefore reached before the stack ends for parents
    /// of up to about 7.8 KiB in a release build and 2.5 KiB in an unoptimized one. With parents
    /// of 8 KiB that stack overflows at 60 nested creates in a release build and at 20 in an
    /// unoptimized one, before the limit is reached. A parent that large should keep its bulk
    /// behind a pointer, or the limit should be lowered to what the stack holds.
    pub fn max_depth(&mut self, levels: u32) {
        self.max_depth = levels;
    }

    /// Ends the registration phase. The registry cannot change, so every scope created through
    /// it sees the same mods and hooks.
    #[must_use = "the registry is what creates; dropping it drops every registration"]
    pub fn build(mut self) -> Registry {
        // EVO: apply what the app disabled, then give every hook its slot. Until here a hook is
        // tied to its mod by id, so that mods can still be taken out or replaced.
        let mut plan = Plan::default();
        let mut unknown = Vec::new();
        for (disabled, named) in &self.disabled {
            let id = match disabled {
                Disabled::Key(key) => self.keys.get(key).copied(),
                Disabled::Child(parent, child) => self.attached.get(&(*parent, *child)).map(|(_, id)| *id),
            };
            match id {
                Some(id) => drop(plan.removed.insert(id)),
                None => unknown.push(named.as_str()),
            }
        }
        assert!(unknown.is_empty(), "di: disabled, but never registered: {}", unknown.join(", "));
        for edit in &self.edits {
            edit(&mut self.tables, &mut Edit::Mods(&mut plan));
        }
        for edit in &self.edits {
            edit(&mut self.tables, &mut Edit::Hooks(&plan));
        }
        Registry { tables: self.tables, max_depth: self.max_depth }
    }

    /// The table of type `T`, created empty on first use. Out of line: one copy per table,
    /// however many mods and hooks register in it.
    #[inline(never)]
    fn table_mut<T: Table>(&mut self) -> &mut T {
        self.tables
            .entry(TypeId::of::<T>())
            .or_insert_with(|| {
                self.edits.push(edit_table::<T>);
                Box::new(T::default())
            })
            .downcast_mut()
            .expect("a table is stored under its own TypeId")
    }
}

impl Default for Builder {
    fn default() -> Builder {
        Builder::new()
    }
}

impl fmt::Debug for Builder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Builder").field("max_depth", &self.max_depth).finish_non_exhaustive()
    }
}

/// The mod that [`Builder::attach`] just registered: registers the hooks that get its child.
///
/// It borrows the builder, so a mod registers its hooks before the next mod is attached. That
/// keeps the hooks of every event in the order of the children they belong to, which lets an
/// emit find them in one pass along the chain.
pub struct Attached<'b, P, C> {
    builder: &'b mut Builder,
    /// EVO: the id of the mod. The slot of its child is assigned by `build`.
    id: u32,
    types: PhantomData<fn(&mut P, &mut C)>,
}

impl<P: 'static, C: 'static> Attached<'_, P, C> {
    /// EVO: registers this mod under the key `K`, a type the mod crate publishes, so that the
    /// app can disable or replace it. A pure patch gets an identity this way.
    ///
    /// # Panics
    ///
    /// If another mod is registered under `K`.
    pub fn key<K: 'static>(self) -> Self {
        let taken = self.builder.keys.insert(TypeId::of::<K>(), self.id);
        assert!(taken.is_none_or(|id| id == self.id), "di: the key `{}` is used twice", type_name::<K>());
        self
    }

    /// Registers a hook for the shared event `E`: whenever a scope of `P` emits `E`, `hook`
    /// gets the parent, this mod's child and the arguments. The hooks of an event run in
    /// registration order.
    ///
    /// `E` must be an event of `P`; an event of another parent type does not compile. The event
    /// is named on the call, `.on::<Render>(|cx, window, logger, args| ..)`, and the types of
    /// the closure's parameters follow from it.
    pub fn on<E>(self, hook: impl Fn(Cx<'_>, &P, &C, &mut E::Args<'_>) + 'static) -> Self
    where
        E: Event<Parent = P>,
    {
        let call = Box::new(move |cx: Cx<'_>, parent: &P, child: &dyn Any, args: &mut E::Args<'_>| {
            // The child in this mod's slot is a `C` in every scope this registry created.
            let Some(child) = child.downcast_ref::<C>() else { foreign_scope(type_name::<P>(), type_name::<C>()) };
            hook(cx, parent, child, args)
        });
        self.builder.table_mut::<SharedHooks<E>>().push(self.id, call);
        self
    }

    /// Registers a hook for the exclusive event `E`: whenever a scope of `P` emits `E`, `hook`
    /// gets the parent and this mod's child, both mutable, and the arguments.
    ///
    /// `E` must be an event of `P`; an event of another parent type does not compile.
    pub fn on_mut<E>(self, hook: impl Fn(Cx<'_>, &mut P, &mut C, &mut E::Args<'_>) + 'static) -> Self
    where
        E: EventMut<Parent = P>,
    {
        let call = Box::new(move |cx: Cx<'_>, parent: &mut P, child: &mut dyn Any, args: &mut E::Args<'_>| {
            let Some(child) = child.downcast_mut::<C>() else { foreign_scope(type_name::<P>(), type_name::<C>()) };
            hook(cx, parent, child, args)
        });
        self.builder.table_mut::<ExclusiveHooks<E>>().push(self.id, call);
        self
    }
}

/// The create phase: the mods of every parent type and the hooks of every event, fixed.
///
/// It has no method that registers, and nothing in it changes when it is used. Share it any way
/// a plain value can be shared on one thread: by reference, in an `Rc`, or leaked.
pub struct Registry {
    tables: Tables,
    max_depth: u32,
}

impl Registry {
    /// A context at nesting depth zero: where the app starts to create and emit.
    ///
    /// Constructors and hooks must pass on the `Cx` they receive instead. A context taken from
    /// here inside one of them counts from zero again, which disarms [`Builder::max_depth`].
    pub fn cx(&self) -> Cx<'_> {
        Cx { registry: self, depth: 0 }
    }

    /// The table of type `T`, if anything was registered in it.
    #[inline]
    fn table<T: 'static>(&self) -> Option<&T> {
        // The table stored under the id of `T` is a `T`, so this downcast always succeeds.
        self.tables.get(&TypeId::of::<T>())?.downcast_ref()
    }
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registry").field("max_depth", &self.max_depth).finish_non_exhaustive()
    }
}

/// What creates and emits: the registry, and how deep the current create or emit is nested in
/// others. Passed by value to every constructor and hook, which pass it on.
#[derive(Clone, Copy)]
pub struct Cx<'r> {
    registry: &'r Registry,
    depth: u32,
}

impl<'r> Cx<'r> {
    /// Runs every mod of `P` on `parent`, in registration order, and returns the parent together
    /// with the children the mods produced.
    ///
    /// If a constructor panics, the children built so far are dropped newest first, then the
    /// parent, and the panic continues.
    ///
    /// # Panics
    ///
    /// If `P` has mods and this create is already nested [`Builder::max_depth`] levels deep.
    /// That is where a mod that creates its own parent type again, without an end, arrives.
    // Inlined, so that for a type without mods the caller pays a lookup that misses and no call.
    #[inline]
    pub fn create<P: 'static>(self, parent: P) -> Scope<P> {
        let mut scope = Scope { children: Chain { oldest: None }, parent };
        if let Some(mods) = self.registry.table::<Mods<P>>() {
            self.run_mods(mods, &mut scope);
        }
        scope
    }

    /// Runs `mods` on the parent of `scope` and appends their children to it.
    ///
    /// The scope owns every child from the moment it exists, so when a constructor panics the
    /// caller's unwind drops the scope like a finished one: children newest first, then the
    /// parent.
    fn run_mods<P: 'static>(self, mods: &Mods<P>, scope: &mut Scope<P>) {
        let cx = self.nested("creating", type_name::<P>);
        // A cursor on the last link: appending does not walk the chain.
        let mut tail = &mut scope.children.oldest;
        for run in &mods.run {
            if let Some(node) = run(cx, &mut scope.parent) {
                tail = &mut tail.insert(node).next;
            }
        }
    }

    /// How many creates and emits this context is nested in.
    pub fn depth(self) -> u32 {
        self.depth
    }

    /// The context of what runs inside a create or an emit. `name` is called only to report
    /// that the limit is reached.
    #[inline]
    fn nested(self, doing: &'static str, name: fn() -> &'static str) -> Cx<'r> {
        if self.depth >= self.registry.max_depth {
            too_deep(doing, name(), self.depth);
        }
        Cx { registry: self.registry, depth: self.depth + 1 }
    }
}

impl fmt::Debug for Cx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cx").field("depth", &self.depth).finish_non_exhaustive()
    }
}

/// A parent together with the children its mods attached to it.
///
/// Dereferences to the parent. Dropping the scope drops the children, newest first, and then the
/// parent.
pub struct Scope<P> {
    // Field order is drop order: the children go before the parent.
    children: Chain,
    parent: P,
}

impl<P> Scope<P> {
    /// The child of type `C`, if a mod attached one.
    pub fn child<C: 'static>(&self) -> Option<&C> {
        self.children.get()
    }

    /// The child of type `C`, mutable.
    pub fn child_mut<C: 'static>(&mut self) -> Option<&mut C> {
        self.children.get_mut()
    }

    /// How many children this scope holds. Pure patches leave none.
    pub fn child_count(&self) -> usize {
        self.children.len()
    }

    /// The parent and the children, both mutable at once.
    pub fn parts(&mut self) -> (&mut P, Children<'_>) {
        (&mut self.parent, Children { chain: &mut self.children })
    }

    /// Drops the children, newest first, and returns the parent as the mods left it: what they
    /// changed in it stays changed, and nothing of them is in it.
    pub fn into_parent(self) -> P {
        let Scope { children, parent } = self;
        drop(children);
        parent
    }
}

impl<P: 'static> Scope<P> {
    /// Runs the hooks registered for the shared event `E`, in registration order. Each gets the
    /// parent, its own child and `args`.
    ///
    /// A hook cannot reach this scope, so it cannot emit on it again. It may create and use
    /// other scopes through the `Cx` it receives.
    ///
    /// # Panics
    ///
    /// - If `E` has hooks and this emit is already nested [`Builder::max_depth`] levels deep.
    /// - If this scope was created through another registry than the one of `cx` and a hook's
    ///   child is not where the registry of `cx` attaches it.
    // Inlined, so that for an event without hooks the caller pays a lookup that misses and no
    // call.
    #[inline]
    pub fn emit<E: Event<Parent = P>>(&self, cx: Cx<'_>, args: &mut E::Args<'_>) {
        if let Some(hooks) = cx.registry.table::<SharedHooks<E>>() {
            self.run_shared(hooks, cx, args);
        }
    }

    fn run_shared<E: Event<Parent = P>>(&self, hooks: &SharedHooks<E>, cx: Cx<'_>, args: &mut E::Args<'_>) {
        let cx = cx.nested("emitting", type_name::<E>);
        // `node` is the child in slot `at`. Hooks are registered in the order of their mods, so
        // their slots only grow and one pass along the chain serves them all.
        let mut node = self.children.oldest.as_deref();
        let mut at = 0;
        for hook in &hooks.0 {
            let child: &dyn Any = match hook.slot {
                None => &(),
                Some(slot) => {
                    while at < slot {
                        node = node.and_then(|node| node.next.as_deref());
                        at += 1;
                    }
                    // A missing child is reported by the hook, which knows the type it expects.
                    match node {
                        Some(node) => &node.value,
                        None => &(),
                    }
                }
            };
            (hook.call)(cx, &self.parent, child, args);
        }
    }

    /// Runs the hooks registered for the exclusive event `E`, in registration order. Each gets
    /// the parent and its own child, both mutable, and `args`.
    ///
    /// # Panics
    ///
    /// As [`Scope::emit`].
    #[inline]
    pub fn emit_mut<E: EventMut<Parent = P>>(&mut self, cx: Cx<'_>, args: &mut E::Args<'_>) {
        if let Some(hooks) = cx.registry.table::<ExclusiveHooks<E>>() {
            self.run_exclusive(hooks, cx, args);
        }
    }

    fn run_exclusive<E: EventMut<Parent = P>>(
        &mut self,
        hooks: &ExclusiveHooks<E>,
        cx: Cx<'_>,
        args: &mut E::Args<'_>,
    ) {
        let cx = cx.nested("emitting", type_name::<E>);
        // What a hook without a child is lent in its place.
        let mut unit = ();
        // `link` is the link to the child in slot `at`; see `run_shared`.
        let mut link = &mut self.children.oldest;
        let mut at = 0;
        for hook in &hooks.0 {
            let child: &mut dyn Any = match hook.slot {
                None => &mut unit,
                Some(slot) => {
                    while at < slot {
                        let Some(node) = link else { break };
                        link = &mut node.next;
                        at += 1;
                    }
                    match link {
                        Some(node) => &mut node.value,
                        None => &mut unit,
                    }
                }
            };
            (hook.call)(cx, &mut self.parent, child, args);
        }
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

/// The children of a scope, lent next to its parent by [`Scope::parts`].
pub struct Children<'a> {
    chain: &'a mut Chain,
}

impl Children<'_> {
    /// The child of type `C`, if a mod attached one.
    pub fn get<C: 'static>(&self) -> Option<&C> {
        self.chain.get()
    }

    /// The child of type `C`, mutable.
    pub fn get_mut<C: 'static>(&mut self) -> Option<&mut C> {
        self.chain.get_mut()
    }

    /// How many children there are.
    pub fn len(&self) -> usize {
        self.chain.len()
    }

    /// Whether the scope holds no child.
    pub fn is_empty(&self) -> bool {
        self.chain.oldest.is_none()
    }
}

/// A link of the chain a scope keeps its children in.
type Link = Option<Box<Node<dyn Any>>>;

/// One child and the link to the child attached after it, in one allocation.
struct Node<C: ?Sized> {
    next: Link,
    value: C,
}

/// Boxes a child as a node of a chain.
///
/// A function of its own because of unoptimized builds. There every local has a stack slot for
/// the whole call, so written in place the node would be assembled in a slot of the frame that
/// calls the constructor, and a constructor that nests another create would run on top of it:
/// one more copy of the child per level of nesting.
fn node<C: 'static>(value: C) -> Box<Node<dyn Any>> {
    Box::new(Node { next: None, value })
}

/// The children of one scope, oldest first: the order in which hooks find them. Dropping it
/// drops them newest first.
struct Chain {
    oldest: Link,
}

impl Chain {
    fn get<C: 'static>(&self) -> Option<&C> {
        let mut link = &self.oldest;
        while let Some(node) = link {
            if let Some(child) = node.value.downcast_ref() {
                return Some(child);
            }
            link = &node.next;
        }
        None
    }

    fn get_mut<C: 'static>(&mut self) -> Option<&mut C> {
        let mut link = &mut self.oldest;
        while let Some(node) = link {
            // Tested first and downcast after: a borrow that is returned from one branch only
            // would keep `link` borrowed in the other.
            if node.value.is::<C>() {
                return node.value.downcast_mut();
            }
            link = &mut node.next;
        }
        None
    }

    fn len(&self) -> usize {
        let mut count = 0;
        let mut link = &self.oldest;
        while let Some(node) = link {
            count += 1;
            link = &node.next;
        }
        count
    }
}

impl Drop for Chain {
    // Inlined into the code that drops a scope, so that a scope without children costs one test.
    #[inline]
    fn drop(&mut self) {
        if self.oldest.is_some() {
            drop_newest_first(self.oldest.take());
        }
    }
}

/// Drops the children of a chain in a loop. The drop glue of the nodes will not do: it would
/// drop the oldest child first, and recurse once per child.
fn drop_newest_first(oldest: Link) {
    // Turn the chain around. No code of a child runs here, so nothing can panic half way.
    let mut newest = None;
    let mut rest = oldest;
    while let Some(mut node) = rest {
        rest = std::mem::replace(&mut node.next, newest);
        newest = Some(node);
    }
    drop_reversed(newest);
}

/// Drops a chain that was turned around, in which every node links to the child attached before
/// it, from its head.
fn drop_reversed(newest: Link) {
    // The children that are still to go stay in `rest` while one is dropped. If that drop
    // panics, the unwind drops `rest`, which goes on with them, still newest first.
    let mut rest = Rest(newest);
    while let Some(mut node) = rest.0.take() {
        rest.0 = node.next.take();
        drop(node);
    }
}

/// The part of a reversed chain that is still to be dropped.
struct Rest(Link);

impl Drop for Rest {
    #[inline]
    fn drop(&mut self) {
        // Empty, unless a child panicked while it was dropped.
        if self.0.is_some() {
            drop_reversed(self.0.take());
        }
    }
}

/// One registered mod of `P` in erased form: runs the constructor and boxes its child, or
/// returns `None` for a pure patch.
type Mod<P> = Box<dyn Fn(Cx<'_>, &mut P) -> Link>;

/// EVO: the erased form of a constructor (was inline in `Builder::attach`).
///
/// The closure captures the constructor alone, so a constructor without captures is registered
/// without an allocation. `is_unit` is a constant of each instance.
fn erase<P: 'static, C: 'static>(constructor: impl Fn(Cx<'_>, &mut P) -> C + 'static) -> Mod<P> {
    Box::new(move |cx, parent| {
        let child = constructor(cx, parent);
        if is_unit::<C>() {
            return None;
        }
        Some(node(child))
    })
}

/// The mods of `P`, in registration order.
struct Mods<P> {
    run: Vec<Mod<P>>,
    /// EVO: per mod, its id and whether it keeps a child. Emptied when the registry is locked.
    ids: Vec<(u32, bool)>,
}

impl<P> Default for Mods<P> {
    fn default() -> Self {
        Mods { run: Vec::new(), ids: Vec::new() }
    }
}

impl<P: 'static> Table for Mods<P> {
    fn edit(&mut self, edit: &mut Edit<'_>) {
        let Edit::Mods(plan) = edit else { return };
        let mut ids = std::mem::take(&mut self.ids).into_iter();
        let mut slots = 0;
        self.run.retain(|_| {
            let (id, keeps_a_child) = ids.next().expect("an id per mod");
            if plan.removed.contains(&id) {
                return false;
            }
            if keeps_a_child {
                plan.slots.insert(id, slots);
                slots += 1;
            }
            true
        });
    }
}

/// A hook as the registry keeps it.
struct Hook<F: ?Sized> {
    /// The position of its child among the children of the parent; `None` if it has none.
    slot: Option<u32>,
    /// The hook behind a signature that takes the child erased. A hook without captures is not
    /// allocated.
    call: Box<F>,
}

/// A hook of the shared event `E` in erased form: it gets its child as the chain stores it.
type SharedCall<E> = dyn Fn(Cx<'_>, &<E as Event>::Parent, &dyn Any, &mut <E as Event>::Args<'_>);

/// A hook of the exclusive event `E` in erased form.
type ExclusiveCall<E> = dyn Fn(Cx<'_>, &mut <E as EventMut>::Parent, &mut dyn Any, &mut <E as EventMut>::Args<'_>);

/// The hooks of the shared event `E`, in registration order, and (EVO) the id of the mod each
/// belongs to, which is emptied when the registry is locked.
struct SharedHooks<E: Event>(Vec<Hook<SharedCall<E>>>, Vec<u32>);

/// The hooks of the exclusive event `E`, in registration order.
struct ExclusiveHooks<E: EventMut>(Vec<Hook<ExclusiveCall<E>>>, Vec<u32>);

impl<E: Event> Default for SharedHooks<E> {
    fn default() -> Self {
        SharedHooks(Vec::new(), Vec::new())
    }
}

impl<E: EventMut> Default for ExclusiveHooks<E> {
    fn default() -> Self {
        ExclusiveHooks(Vec::new(), Vec::new())
    }
}

impl<E: Event> SharedHooks<E> {
    fn push(&mut self, owner: u32, call: Box<SharedCall<E>>) {
        self.0.push(Hook { slot: None, call });
        self.1.push(owner);
    }
}

impl<E: EventMut> ExclusiveHooks<E> {
    fn push(&mut self, owner: u32, call: Box<ExclusiveCall<E>>) {
        self.0.push(Hook { slot: None, call });
        self.1.push(owner);
    }
}

impl<E: Event> Table for SharedHooks<E> {
    fn edit(&mut self, edit: &mut Edit<'_>) {
        edit_hooks(&mut self.0, &mut self.1, edit);
    }
}

impl<E: EventMut> Table for ExclusiveHooks<E> {
    fn edit(&mut self, edit: &mut Edit<'_>) {
        edit_hooks(&mut self.0, &mut self.1, edit);
    }
}

/// EVO: applies `edit` to the hooks of one event and the ids of their mods.
fn edit_hooks<F: ?Sized>(hooks: &mut Vec<Hook<F>>, owners: &mut Vec<u32>, edit: &mut Edit<'_>) {
    let mut owned: Vec<(u32, Hook<F>)> = owners.drain(..).zip(hooks.drain(..)).collect();
    match edit {
        Edit::Mods(_) => {}
        Edit::DropHooksOf(id) => owned.retain(|(owner, _)| owner != id),
        Edit::Hooks(plan) => {
            owned.retain(|(owner, _)| !plan.removed.contains(owner));
            // Ids grow in registration order, so this changes the order only for the hooks of a
            // replacement, which registered late under the id of the mod it replaced. It is what
            // keeps the slots of an event's hooks growing, which the dispatch relies on.
            owned.sort_by_key(|(owner, _)| *owner);
            for (owner, hook) in &mut owned {
                hook.slot = plan.slots.get(owner).copied();
            }
            hooks.extend(owned.into_iter().map(|(_, hook)| hook));
            return;
        }
    }
    for (owner, hook) in owned {
        owners.push(owner);
        hooks.push(hook);
    }
}

/// Every table of a registry, each stored as `dyn Any` under its own `TypeId`: a `Mods<P>` per
/// parent type, a `SharedHooks<E>` or `ExclusiveHooks<E>` per event.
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

/// Whether `C` is `()`, the child type of a pure patch.
fn is_unit<C: 'static>() -> bool {
    TypeId::of::<C>() == TypeId::of::<()>()
}

#[cold]
#[inline(never)]
#[track_caller]
fn already_attached(child: &str, parent: &str, first: &Location<'_>, again: &Location<'_>) -> ! {
    panic!(
        "di: `{child}` is already attached to `{parent}`: first at {first}, again at {again}; \
         a parent type has one child of a type"
    )
}

#[cold]
#[inline(never)]
fn too_deep(doing: &str, name: &str, depth: u32) -> ! {
    panic!(
        "di: {doing} `{name}` inside {depth} nested creates and emits, the limit set by Builder::max_depth; \
         a constructor or hook that does this every time it runs never finishes"
    )
}

#[cold]
#[inline(never)]
fn foreign_scope(parent: &str, child: &str) -> ! {
    panic!(
        "di: this scope of `{parent}` has no `{child}` where the registry of this Cx attaches one; \
         the scope was created through another registry"
    )
}


#[cfg(test)]
#[path = "../../../../../attach/di/src/tests.rs"] // EVO: the unit tests of the build under test, unchanged
mod tests;
