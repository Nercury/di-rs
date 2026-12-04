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
//! and the child, so it lends both to the hook, and a mod's state needs no `Rc` and no `Weak`.
//! How plain that state is depends on the kind of the event. A hook of an exclusive event
//! ([`EventMut`]) gets `&mut` to the parent and to its child: state that changes there is a
//! plain field. A hook of a shared event ([`Event`]) gets `&`: state that changes while a shared
//! event runs, a count of renderings or a cache, is a `Cell`, as it is behind any `&`.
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
//!   child type panics where it is called, and the message names both call sites, or says that
//!   one call ran twice. Pure patches have no identity: every `attach` that returns `()` adds
//!   one.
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
//!   message that names the type, instead of overflowing the stack. A create and an emit that
//!   run inside each other take a level each, so mods that alternate them get half as many
//!   rounds as levels.
//! - **Checked at compile time:** registering after [`Builder::build`]; a hook for an event of
//!   another parent type; emitting an event on a scope of another parent type; mutating the
//!   parent or the child in a hook of a shared event; emitting an exclusive event through
//!   `&Scope`; `on` or `emit` for an exclusive event and `on_mut` or `emit_mut` for a shared
//!   one, where the error names the method to use; a parent type that borrows. A hook gets the
//!   parent and its own child but never the scope, so it cannot emit on the scope that is
//!   calling it. A scope that is created and not kept is a warning (`must_use`).
//! - **Checked when registering,** with a panic that is reported at the caller: a second child
//!   of a type for one parent type; a mod of a `Scope<X>` where `X` was meant; a depth limit of
//!   zero.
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
//! - **How deep a scope owns.** The limit bounds creates and emits that run inside each other,
//!   not the depth of what a scope owns. A loop that creates a parent which carries the scope
//!   created before it builds scopes inside scopes to any depth with no create nested in
//!   another. Dropping the outermost one then recurses once per level, as dropping any list of
//!   boxes does: about 200 bytes of stack per level in a release build and 1 KiB in an
//!   unoptimized one (check r7 of the `app` crate measures it).
//! - **Which registry a scope came from.** [`Scope::emit`] takes the hooks from the registry of
//!   the `Cx` it is given. With the `Cx` of another registry it panics as soon as a hook's child
//!   is not where that registry attaches it; if both registries attach the same child types in
//!   the same order, the other registry's hooks run. A scope does not need its registry to stay
//!   alive, and what it is used with afterwards is not checked either.
//! - **What is done to the parent through `&mut P`.** Whoever holds the scope, through
//!   `DerefMut`, and every constructor and every hook of an exclusive event, through the
//!   `&mut P` they are lent, can replace the whole parent (`*parent = other`, `mem::swap`). The
//!   children that were built for the old parent stay. A write to a field of the parent emits
//!   nothing.
//! - **Registrations nothing uses.** A mod of a type that is never created through the registry
//!   (a nested parent that a mod builds without [`Cx::create`] is the likely case), a hook for
//!   an event nobody emits and a registration function that was never called are all accepted
//!   and do nothing. A registration function that runs twice applies its pure patches twice.
//! - **A child asked for under the wrong type.** [`Scope::child`] returns `None` for a type
//!   that is not attached, which is also what a mod that is not registered looks like.
//!
//! # What each role has to know
//!
//! **The crate that defines a parent type** writes plain data, a marker type per event, and the
//! behaviour as functions or an extension trait on `Scope<P>` that take a [`Cx`].
//!
//! - Any `'static` type can be a parent. A type that borrows cannot: mods are found by
//!   `TypeId`. Borrowed data reaches mods through the arguments of an event.
//! - The kind of an event binds every mod, see [`Event`]: shared events work through `&Scope`
//!   and make mods keep what they change in a `Cell`; exclusive events need `&mut Scope` and let
//!   mods be plain structs. Changing the kind later breaks every hook and every emitter.
//! - Mods take part only where an event is emitted. Behaviour of the same name on the bare
//!   parent would be reached through `Deref` and run without them.
//! - `Scope<P>` is a type of this crate, so the orphan rule keeps the base crate from
//!   implementing `Display`, `PartialEq` or another foreign trait for it. An adapter that holds
//!   `&Scope<P>` and a `Cx` can implement them.
//! - Arguments are lent to every hook as `&mut`: they can lend a buffer and collect owned
//!   results. A hook cannot store a borrow of the parent or of its child in them. Arguments that
//!   only the base crate can construct keep other crates from starting an emit; a hook can
//!   still pass the arguments it was lent on to another scope of the same parent type.
//! - A scope has seven methods of its own: `child`, `child_mut`, `child_count`, `parts`,
//!   `into_parent`, `emit` and `emit_mut`. A method of the parent with one of these names is
//!   hidden behind them, without a word from the compiler where the signatures agree, and is
//!   reached as `(*scope).parts()`.
//!
//! **A mod crate** writes one registration function, `#[track_caller] pub fn register(builder:
//! &mut di::Builder, ..)`. With `track_caller`, what `di` reports about a registration names the
//! place in the main crate that ran the function.
//!
//! - A constructor that returns `()` is a patch, and one that ends in a stray `;` returns `()`:
//!   what it built dies inside it. For a nested parent the compiler warns, because [`Scope`] is
//!   `must_use`; a child type of the mod's own can be marked `must_use` for the same effect.
//! - A parent type has one child of a type. A mod attaches a type of its own, never a common
//!   one: two crates that both attach a `String` to one parent type cannot be registered
//!   together, and only one of them can fix that.
//! - A child that is created through [`Cx::create`] is a parent itself, and it has two names.
//!   Its mods register for `T`. In the scope of its own parent it is a `Scope<T>`: that is what
//!   hooks get and what [`Scope::child`] finds, and `child::<T>()` finds nothing. A mod that
//!   attaches one does well to export an accessor that spells the type.
//! - A hook gets the parent and its own child, never the scope: it cannot read the child of
//!   another mod and cannot emit on its own parent. Mods of one parent meet in the parent's
//!   fields and in the arguments of its events. An event does not reach a nested scope by
//!   itself; the mod that attached that scope forwards it by emitting on it.
//! - Constructors and hooks are `Fn + 'static`: what they capture is configuration, cloned for
//!   every parent. State belongs in the child.
//! - A child's `Drop` gets the child alone: no parent and no `Cx`, so nothing can be emitted
//!   while a scope is dropped. Teardown that needs the parent or other mods is an event that
//!   the holder emits before it drops the scope; a scope dropped without it skips those hooks.
//! - Constructors and hooks pass on the `Cx` they are given.
//!
//! **The main crate** runs every registration function, locks, and passes a `Cx` to every create
//! and to every behaviour.
//!
//! - Each registration function runs exactly once, also those of crates that other mods build
//!   on, in the order in which patches and hooks are to run. A missing one is silent, a child
//!   registered twice panics, a patch registered twice runs twice. A mod crate therefore does
//!   not run the registration of a crate it builds on.
//! - A `Cx` borrows the registry and has to come from the registry that created the scope it is
//!   used with. Where no local reference reaches: one struct that owns the registry and the
//!   scopes and takes the context from its own field; an adapter that carries a scope and a
//!   context into a signature that has no room for one; an `Rc<Registry>` or a leaked registry
//!   (`Cx<'static>`) for callbacks that have to be `'static`.
//! - What mods are to see goes through the behaviour of the base crate. A field of the parent
//!   that is written through the scope changes without an event.
//!
//! # Costs
//!
//! Counted and timed by the `measure` crate of this build: release profile, x86-64 Windows, one
//! pinned core on which an allocation plus its free takes 20 ns. Counts and sizes are exact.
//! Times are the fastest of 7 runs of a million iterations, in the fastest of eight placements
//! of the stack and the heap. Single measurements say less than their digits: from one
//! measurement to the next a resize plus a rendering came out between 14 and 19 ns above the
//! floor, and one build of a comparison program disagreed with the others by 9 ns about the
//! same code (`measure::timing` has what was seen). The ranges are over sixteen runs, eight of
//! them of executables linked at other addresses; read the times as ratios.
//!
//! - **A scope** is the parent plus 16 bytes. It allocates nothing itself.
//! - **A parent whose type has no mods, and a patch.** A create looks the type up by `TypeId`,
//!   in the code of the caller. For a type without mods the lookup misses and that is all; a
//!   patch is the lookup and one indirect call. Neither allocates and nothing is stored. On top
//!   of the 10 ns that moving and dropping a 48-byte window take, the miss costs 3 to 5 ns and a
//!   patch 5 to 9 ns. Which end of each range it is depends on whether the window was built
//!   earlier or is put together right in front of the create, and the two forms disagree about
//!   how much of the sum is the patch (5.5 ns or nothing), so only the sums are figures to keep.
//!   A parent of 8 bytes pays 1.4 ns for the miss.
//! - **A child:** its constructor and one allocation, which holds the child and the link to the
//!   next one (16 bytes). A zero-sized child takes that allocation too, and so does a child that
//!   is an `Option` and `None`. A window with one child of 16 bytes takes 39 ns to create and
//!   drop, the bare window 10 ns.
//! - **The editor scenario** (a window with a patch, a child, and a child that is a scope with a
//!   child of its own): 5 allocations and 229 bytes, of which 2 and 101 are what the mods would
//!   allocate without `di`; 134 to 140 ns against 60 to 62 ns written by hand, 2.2 to 2.3 times.
//!   The difference is three allocations and about 16 ns.
//! - **An emit:** one lookup by `TypeId` and one checked downcast to find the event's hooks;
//!   then per hook two indirect calls (the hook, and the type check of its child) and a step
//!   along the chain of children for every child between the previous hook's and its own. An
//!   event without hooks costs the lookup, which misses: 1 ns. With one hook 5.6 ns, with three
//!   11.5 ns. In the scenario one resize plus one rendering, two emits and three hooks, take 15
//!   to 18 ns more than the same written by hand.
//! - **Against `attach-components`,** the candidate design whose hooks this one took over,
//!   measured in the same process by the `versus` workspace next to this one. Step 1 asked for
//!   a resize plus a rendering that cost less than there, and that is not met: the two windows
//!   take the same time within 2 ns, 77 to 81 ns, and add 15 to 18 ns to their hand-written
//!   floors, although the scenario of `attach-components` emits once more and runs one more
//!   hook per rendering. At equal work an emit with one hook costs 5.5 ns here and 4.0 ns
//!   there, every further hook 2.9 against 2.2 ns, and an emit that nobody hooks 1.0 against
//!   0.4 ns. The 1.5 ns per emit are the lookup through the registry, where
//!   `attach-components` follows a pointer that each of its scopes holds; per hook, this build
//!   steps along a chain where that one indexes a vector.
//! - **[`Scope::child`]:** a walk along the chain with one checked downcast per child passed:
//!   1.2 ns for the first child, 2.2 ns for the second. Every downcast is an indirect call, and
//!   among thousands of child types each goes to another target: at 10,000 children the lookup
//!   of the last one takes 14 ns per child passed, 0.14 ms in all.
//! - **Many hooks.** An emit steps past a child that has no hook in 1.5 ns. A hook of each of
//!   10,000 different mods takes 30 ns, ten times what a hook costs among three (check r2 of
//!   the `app` crate measures both).
//! - **Dropping a scope with children:** one pass that turns the chain around, then one that
//!   drops: 0.3 to 1.2 ns per child on top of dropping the children themselves.
//! - **Registering** the scenario's four mods and locking: 14 allocations, 1064 bytes, once.
//!
//! # Commands
//!
//! From the workspace root, `research/attach`:
//!
//! - `cargo +stable run -p app`: the editor scenario and the checks c1 to c11, r1 to r7 and x1.
//!   Run it with `--release` as well: r2 and r7 report on the profile they run in.
//! - `cargo +stable build --release -p measure`, then `target\release\measure.exe`: allocations,
//!   bytes and time of the scenario (the docs of `measure::launch` say why the executable is
//!   started directly).
//! - `target\release\variants.exe`, built by the same command: the alternatives to the chain,
//!   the drop loop, the hook tables and the dispatch, side by side.
//! - `cargo +stable run --release -p measure --bin layouts`: the scenario's measurements for the
//!   same source linked at different addresses.
//! - `cargo +stable test -p di`: this crate's tests.
//! - `cargo +stable tree -p editor-core --edges normal`: the base crate depends on `di` alone.
//! - In `research/attach/versus`, a workspace of its own because it needs the sibling directory
//!   `research/attach-components`: `cargo +stable build --release`, then
//!   `target\release\versus.exe` for this build next to `attach-components` in one process,
//!   and `target\release\positions.exe` for what the position of the stack and the moment do
//!   to a timing.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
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
///
/// The kind of an event is part of its contract with every mod. A hook of a shared event gets
/// `&` to its child, so a mod that changes its state while this event runs (counts renderings,
/// fills a cache) has to keep that state in a `Cell`; only [`EventMut`] lets it be a plain
/// field. Turning one kind into the other later breaks every hook, `on` to `on_mut`, and every
/// emitter.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a shared event",
    label = "`on` and `emit` take a shared event: a type that implements `di::Event`",
    note = "if `{Self}` implements `di::EventMut` it is an exclusive event: register its hooks with `on_mut` and emit it with `emit_mut`"
)]
pub trait Event: 'static {
    /// The parent type whose scopes emit this event.
    type Parent: 'static;
    /// What the emitter passes to the hooks. Every hook gets it as `&mut`, one after the other,
    /// so the arguments can lend a buffer to write to (`&'a mut String`) or collect results.
    type Args<'a>;
}

/// An event whose hooks get exclusive access to the parent and to their own child.
///
/// Like [`Event`], but emitted with [`Scope::emit_mut`], which needs `&mut Scope`. Its hooks
/// change the parent and their child as plain fields.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an exclusive event",
    label = "`on_mut` and `emit_mut` take an exclusive event: a type that implements `di::EventMut`",
    note = "if `{Self}` implements `di::Event` it is a shared event: register its hooks with `on` and emit it with `emit`"
)]
pub trait EventMut: 'static {
    /// The parent type whose scopes emit this event.
    type Parent: 'static;
    /// What the emitter passes to the hooks, as `&mut`, one after the other.
    type Args<'a>;
}

/// The registration phase: collects mods and hooks, then turns into a [`Registry`].
pub struct Builder {
    tables: Tables,
    /// Where each `(parent, child)` type pair was attached, to reject a second one and name both.
    attached: HashMap<(TypeId, TypeId), &'static Location<'static>>,
    max_depth: u32,
}

impl Builder {
    /// A builder without registrations, with the default depth limit.
    pub fn new() -> Builder {
        Builder { tables: Tables::default(), attached: HashMap::new(), max_depth: 64 }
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
    /// Both panics are reported at the caller, or at the caller of a registration function that
    /// is `#[track_caller]` itself.
    ///
    /// - If a child of type `C` is already attached to `P`. The message names the place of the
    ///   first registration and of this one. Where both are one place, it says that the call ran
    ///   twice, which is what a registration function that was run twice looks like.
    /// - If `P` is a [`Scope`]. Mods are registered for the type that is passed to
    ///   [`Cx::create`]; a mod of `Scope<X>`, which compiles because a scope dereferences to its
    ///   parent, would never run. A scope that is to have mods of its own goes into a type of
    ///   its own.
    #[track_caller]
    pub fn attach<P, C, F>(&mut self, constructor: F) -> Attached<'_, P, C>
    where
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_>, &mut P) -> C + 'static,
    {
        // The closure captures the constructor alone, so a constructor without captures is
        // registered without an allocation. `is_unit` is a constant of each instance.
        let run: Mod<P> = Box::new(move |cx, parent| {
            let child = constructor(cx, parent);
            if is_unit::<C>() {
                return None;
            }
            Some(node(child))
        });
        let child = if is_unit::<C>() { None } else { Some((TypeId::of::<C>(), type_name::<C>())) };
        let slot = self.push_mod(child, run);
        Attached { builder: self, slot, types: PhantomData }
    }

    /// The part of [`Builder::attach`] that is the same for every child type and constructor of
    /// one parent type, kept out of line so that it is compiled once per parent type. `child` is
    /// the type the mod keeps, if it keeps one; returns its slot.
    #[inline(never)]
    #[track_caller]
    fn push_mod<P: 'static>(&mut self, child: Option<(TypeId, &'static str)>, run: Mod<P>) -> Option<u32> {
        if is_scope_name(type_name::<P>()) {
            mod_of_a_scope(type_name::<P>());
        }
        if let Some((id, name)) = child {
            let here = Location::caller();
            // The first registration stays the one on record, also for a caller that catches
            // the panic and goes on.
            match self.attached.entry((TypeId::of::<P>(), id)) {
                Entry::Occupied(first) => already_attached(name, type_name::<P>(), first.get(), here),
                Entry::Vacant(free) => free.insert(here),
            };
        }
        let mods = self.table_mut::<Mods<P>>();
        mods.run.push(run);
        let slot = child.map(|_| mods.slots);
        mods.slots += u32::from(slot.is_some());
        slot
    }

    /// Registers a hook for the shared event `E` that has no child of its own: whenever a scope
    /// of `E::Parent` emits `E`, `hook` gets the parent and the arguments. For a hook that also
    /// gets its mod's child, see [`Attached::on`].
    pub fn on<E: Event>(&mut self, hook: impl Fn(Cx<'_>, &E::Parent, &mut E::Args<'_>) + 'static) {
        let call =
            Box::new(move |cx: Cx<'_>, parent: &E::Parent, _: &dyn Any, args: &mut E::Args<'_>| hook(cx, parent, args));
        self.table_mut::<SharedHooks<E>>().0.push(Hook { slot: None, call });
    }

    /// Registers a hook for the exclusive event `E` that has no child of its own. For a hook
    /// that also gets its mod's child, see [`Attached::on_mut`].
    pub fn on_mut<E: EventMut>(&mut self, hook: impl Fn(Cx<'_>, &mut E::Parent, &mut E::Args<'_>) + 'static) {
        let call = Box::new(move |cx: Cx<'_>, parent: &mut E::Parent, _: &mut dyn Any, args: &mut E::Args<'_>| {
            hook(cx, parent, args)
        });
        self.table_mut::<ExclusiveHooks<E>>().0.push(Hook { slot: None, call });
    }

    /// Sets how many creates and emits may be nested inside each other (a mod that creates a
    /// parent, whose mod creates a parent, and so on) before the next one panics. The default
    /// is 64. With 1, a create runs its mods and an emit its hooks, and none of them may nest
    /// another; `u32::MAX` sets no limit.
    ///
    /// Only creates of types that have mods and emits of events that have hooks count, and a
    /// create and an emit inside each other count one level each: a mod that emits on what it
    /// creates, in a hook of which the next parent is created, gets 32 rounds out of 64 levels.
    ///
    /// # Panics
    ///
    /// If `levels` is 0, which would make every create of a type that has mods panic. The
    /// panic is reported at the caller.
    ///
    /// # What the limit does not bound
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
    ///
    /// Scopes that own each other without their creates running inside each other are not
    /// counted at all; the crate documentation has what dropping them takes.
    #[track_caller]
    pub fn max_depth(&mut self, levels: u32) {
        if levels == 0 {
            no_levels();
        }
        self.max_depth = levels;
    }

    /// Ends the registration phase. The registry cannot change, so every scope created through
    /// it sees the same mods and hooks.
    #[must_use = "the registry is what creates; dropping it drops every registration"]
    pub fn build(self) -> Registry {
        Registry { tables: self.tables, max_depth: self.max_depth }
    }

    /// The table of type `T`, created empty on first use. Out of line: one copy per table,
    /// however many mods and hooks register in it.
    #[inline(never)]
    fn table_mut<T: Default + 'static>(&mut self) -> &mut T {
        self.tables
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(T::default()))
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
    /// The position of the child among the children of a `P`; `None` for a pure patch.
    slot: Option<u32>,
    types: PhantomData<fn(&mut P, &mut C)>,
}

impl<P: 'static, C: 'static> Attached<'_, P, C> {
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
        self.builder.table_mut::<SharedHooks<E>>().0.push(Hook { slot: self.slot, call });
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
        self.builder.table_mut::<ExclusiveHooks<E>>().0.push(Hook { slot: self.slot, call });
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
#[must_use = "a scope that is not kept drops its parent and its children at once"]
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
    ///
    /// A parent that is created again afterwards gets every mod again, and a patch that adds
    /// to what it finds has then added twice.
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

/// The mods of `P`, in registration order.
struct Mods<P> {
    run: Vec<Mod<P>>,
    /// How many of them keep a child: the slot of the next child.
    slots: u32,
}

impl<P> Default for Mods<P> {
    fn default() -> Self {
        Mods { run: Vec::new(), slots: 0 }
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

/// The hooks of the shared event `E`, in registration order.
struct SharedHooks<E: Event>(Vec<Hook<SharedCall<E>>>);

/// The hooks of the exclusive event `E`, in registration order.
struct ExclusiveHooks<E: EventMut>(Vec<Hook<ExclusiveCall<E>>>);

impl<E: Event> Default for SharedHooks<E> {
    fn default() -> Self {
        SharedHooks(Vec::new())
    }
}

impl<E: EventMut> Default for ExclusiveHooks<E> {
    fn default() -> Self {
        ExclusiveHooks(Vec::new())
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

/// Whether `name`, the `type_name` of a type, is that of a [`Scope`].
///
/// Told by the name, because nothing else tells it for every parameter of `Scope` at once. The
/// format of `type_name` is not promised. If it changes so that this stops recognising scopes,
/// mods of a scope are accepted again and do nothing, like every mod of a type that is never
/// created; a test of this crate notices.
fn is_scope_name(name: &str) -> bool {
    // The name of `Scope<()>` without its parameter: what the name of every scope starts with.
    type_name::<Scope<()>>().strip_suffix("()>").is_some_and(|scope| name.starts_with(scope))
}

#[cold]
#[inline(never)]
#[track_caller]
fn already_attached(child: &str, parent: &str, first: &Location<'_>, again: &Location<'_>) -> ! {
    if first == again {
        panic!(
            "di: `{child}` is already attached to `{parent}` by this same call, at {first}: the call ran twice, \
             in a loop or because the registration function around it was run twice (`#[track_caller]` on that \
             function makes this message name the two places that ran it)"
        )
    }
    panic!(
        "di: `{child}` is already attached to `{parent}`: first at {first}, again at {again}; \
         a parent type has one child of a type, so every mod attaches a type of its own"
    )
}

#[cold]
#[inline(never)]
#[track_caller]
fn mod_of_a_scope(scope: &str) -> ! {
    panic!(
        "di: a mod of `{scope}` would never run: mods are registered for the type that is passed to \
         `Cx::create`, which is the parent type and not its scope"
    )
}

#[cold]
#[inline(never)]
#[track_caller]
fn no_levels() -> ! {
    panic!(
        "di: Builder::max_depth(0) would make every create of a type that has mods and every emit of an event \
         that has hooks panic; 1 allows them and forbids nesting one in another, u32::MAX sets no limit"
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
mod tests;

/// What [`is_scope_name`] relies on.
#[cfg(test)]
mod names {
    use super::*;

    /// A type named like `Scope` that is not one.
    mod other {
        pub struct Scope<T>(#[allow(dead_code)] pub T);
    }

    #[test]
    fn a_scope_is_told_by_its_type_name() {
        // What `Builder::attach` relies on to reject a mod of a scope. If a toolchain words type
        // names differently, this fails before a mod of a scope is silently accepted.
        assert!(is_scope_name(type_name::<Scope<()>>()));
        assert!(is_scope_name(type_name::<Scope<String>>()));
        assert!(is_scope_name(type_name::<Scope<Scope<Vec<u8>>>>()));
        assert!(is_scope_name(type_name::<Scope<other::Scope<u8>>>()));
        assert!(!is_scope_name(type_name::<String>()));
        assert!(!is_scope_name(type_name::<Option<Scope<u8>>>()));
        assert!(!is_scope_name(type_name::<Box<Scope<u8>>>()));
        assert!(!is_scope_name(type_name::<other::Scope<u8>>()));
        assert!(!is_scope_name(type_name::<(Scope<u8>, u8)>()));
    }
}
