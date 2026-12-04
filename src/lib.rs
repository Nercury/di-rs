//! Values that are created because their parent is created, ride along with it and die with it.
//!
//! A *mod* of a parent type `P` is a constructor `Fn(Cx, &mut P) -> C`, registered by the crate
//! that owns the mod. Whenever a `P` is created through the registry, every mod of `P` runs, in
//! registration order. It may patch the parent through `&mut P`. What it returns, the *child*,
//! is kept next to the parent in a [`Scope<P>`] until the scope is dropped; a mod that returns
//! `()` is a pure patch and leaves nothing behind. The crate that defines `P` knows nothing about
//! its mods, and `P` holds nothing of them. A mod crate hands its mods to the app as a
//! [`Plugin`]: a type of its own, which the app adds to the [`Builder`].
//!
//! Behaviour that needs the parent and a mod's state at once goes through *events*. A crate
//! declares an event, a marker type that names the parent type and the arguments, and emits it
//! on a scope through the context: `cx.emit::<Render>(&window, &mut args)`. A mod registers
//! hooks for it next to its constructor. The scope owns the parent and the child, so it lends
//! both to the hook, and a mod's state needs no `Rc` and no `Weak`. How plain that state is
//! depends on the kind of the event. A hook of an exclusive event ([`EventMut`]) gets `&mut` to
//! the parent and to its child: state that changes there is a plain field. A hook of a shared
//! event ([`Event`]) gets `&`: state that changes while a shared event runs, a count of
//! renderings or a cache, is a `Cell`, as it is behind any `&`.
//!
//! ```
//! use di::{Builder, Cx, Event, EventMut, Plugin, Scope};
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
//!     cx.emit_mut::<Resized>(window, &mut (width, height));
//! }
//!
//! fn render(window: &Scope<Window>, cx: Cx<'_>) -> String {
//!     let mut out = format!("{} {}x{}", window.title, window.size.0, window.size.1);
//!     cx.emit::<Render>(window, &mut &mut out);
//!     out
//! }
//!
//! // A mod crate: a plugin that registers a patch, and a child with two hooks.
//! struct Logger { resizes: u32 }
//!
//! pub struct LoggerPlugin;
//!
//! impl Plugin for LoggerPlugin {
//!     fn register(self, builder: &mut Builder) {
//!         builder.attach(|_, window: &mut Window| window.dark = true);
//!         builder
//!             .attach(|_, _: &mut Window| Logger { resizes: 0 })
//!             .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
//!             .on::<Render>(|_, _, logger, out| {
//!                 out.push_str(&format!(" resizes={}", logger.resizes))
//!             });
//!     }
//! }
//!
//! // The main crate: add the plugins, lock the registry, then create through it.
//! let mut builder = Builder::new();
//! builder.add(LoggerPlugin);
//! let registry = builder.build();
//! let cx = registry.cx();
//! let mut window = cx.create(Window { title: "main".to_string(), size: (800, 600), dark: false });
//! assert!(window.dark);
//! resize(&mut window, cx, 640, 480);
//! assert_eq!(render(&window, cx), "main 640x480 resizes=1");
//! assert_eq!(Scope::child::<Logger>(&window).map(|logger| logger.resizes), Some(1));
//! ```
//!
//! # Phases
//!
//! A [`Builder`] registers; [`Builder::build`] checks what was declared about plugins and parent
//! types and turns the builder into a [`Registry`], which has no method that registers and no
//! interior mutability. A `Registry` is a plain value: the app keeps it in a local, in an `Rc`
//! or an `Arc`, in a `static`, or leaks it for a `&'static Registry`, as it likes. Neither a
//! [`Scope`] nor anything else here holds a pointer to it. Whoever creates or emits passes a
//! [`Cx`], a `Copy` pair of `&Registry` and the nesting depth.
//!
//! One registry serves any number of threads. What it stores, the constructors and the hooks,
//! is registered as `Send + Sync`, which makes `Registry` and `Cx` `Send + Sync` without an
//! `unsafe impl`. Threads create and emit through it at the same time: nothing in it changes,
//! so nothing is locked or counted. Every thread has scopes of its own. A [`Scope`] is neither
//! `Send` nor `Sync`, whatever its parent type is: it stays on the thread that created it,
//! together with what its mods built. That is why only the registered closures are bounded: a
//! parent type, a child and the arguments of an event can be anything, and a child may hold an
//! `Rc`.
//!
//! ```
//! use std::rc::Rc;
//! use std::thread;
//!
//! use di::{Builder, Scope};
//!
//! struct Job(u32);
//! // A child that is bound to its thread.
//! struct Label(Rc<str>);
//!
//! // The app registers a mod of its own here, without a plugin.
//! let mut builder = Builder::new();
//! builder.attach(|_, job: &mut Job| Label(format!("job {}", job.0).into()));
//! let registry = builder.build();
//!
//! // Every thread takes a context of the one registry and creates scopes of its own.
//! thread::scope(|threads| {
//!     for number in 0..2 {
//!         let cx = registry.cx();
//!         threads.spawn(move || {
//!             let job = cx.create(Job(number));
//!             let label = Scope::child::<Label>(&job).expect("the label rides along");
//!             assert_eq!(*label.0, format!("job {number}"));
//!         });
//!     }
//! });
//! ```
//!
//! # Plugins
//!
//! A mod crate exports one type that implements [`Plugin`], usually a struct whose fields are
//! the crate's configuration, and registers its mods and hooks in [`Plugin::register`]. The app
//! adds it with [`Builder::add`]. The type is the plugin's identity:
//!
//! - **A plugin without fields** runs once however often it is added, so a crate that builds on
//!   it adds it itself: two crates that both add `PalettePlugin` register the palette once.
//! - **A plugin with fields** runs once and panics when it is added again, naming both places,
//!   since two configurations cannot be compared. A crate that builds on it declares the need
//!   with [`Builder::require`] and leaves adding it to the app.
//! - **The app can turn a plugin off** with [`Builder::disable`], or run another in its place
//!   with [`Builder::replace`], which also satisfies what requires the replaced one.
//!
//! [`Builder::build`] reports every unmet requirement and every disabled plugin that nothing
//! tried to add, in one sorted list. While a plugin registers, everything it registers carries
//! the plugin's type name next to the place of the call, in panics, in that list and in
//! [`Error::registered_by`].
//!
//! The registering methods of the builder, [`Builder::attach`] and the rest, are public: a
//! plugin's `register` calls them, and so can the app for mods of its own. What is registered
//! outside of any plugin is reported by its place alone.
//!
//! # Constructors that fail or are async
//!
//! [`Builder::try_attach`] registers a constructor that returns a `Result`, and
//! [`Builder::attach_async`], [`Builder::try_attach_async`] and [`Builder::attach_async_mod`]
//! one that is async. None of them adds a type parameter to `Builder`, `Registry` or `Cx`:
//! every failure is an [`Error`], which boxes the constructor's own error together with the
//! parent type, the child type, the place of the registration and the plugin that made it, and
//! is allocated only when a constructor fails.
//!
//! A parent type is created with the weakest create that can run all of its mods:
//! [`Cx::create`] if none fails and none is async, [`Cx::try_create`] if one may fail,
//! [`Cx::create_async`] if one is async. A create that is too weak for the mods registered
//! panics before any mod runs, at its call site, naming the mod that needs more and the create
//! to use. [`Builder::infallible`] moves that check to [`Builder::build`], for a parent type
//! that the crate which defines it creates with `Cx::create`.
//!
//! A constructor passed to [`Builder::attach`] that returns a `Result` or a future does not
//! compile: [`Child`] has how, and what it does not see.
//!
//! ```
//! use std::fmt;
//!
//! use di::{Builder, Scope};
//!
//! struct Window;
//! struct Connection(&'static str);
//!
//! #[derive(Debug)]
//! struct Offline;
//!
//! impl fmt::Display for Offline {
//!     fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
//!         f.write_str("offline")
//!     }
//! }
//!
//! impl std::error::Error for Offline {}
//!
//! let mut builder = Builder::new();
//! builder.try_attach(|_, _: &mut Window| Ok::<_, Offline>(Connection("db://local")));
//! let registry = builder.build();
//! let window = registry.cx().try_create(Window).expect("the connection opens");
//! let connection = Scope::child::<Connection>(&window).expect("the connection rides along");
//! assert_eq!(connection.0, "db://local");
//! ```
//!
//! # Guarantees
//!
//! - **Order.** The mods of a parent type run in registration order, and a plugin registers
//!   where it is first added. The hooks of an event run in registration order. Children are
//!   dropped newest first, and the parent after them.
//! - **One child per type.** A parent type has at most one child of a given type, which is what
//!   makes [`Scope::child`] unambiguous. A second `attach` of the same parent and child type
//!   panics where it is called. The message names both places, with the plugins that made the
//!   two registrations, and tells two causes apart by the constructor: the same constructor
//!   again is one registration that ran twice, another constructor is a second mod that
//!   attaches the same type. Pure patches have no identity: every `attach` that returns `()`
//!   adds one.
//! - **One run per plugin.** A plugin type registers once. Adding it again is skipped if it has
//!   no fields and panics if it has; disabling it after it ran panics.
//! - **A panic in a constructor** drops the children built so far, newest first, then the
//!   parent, and continues. The registry keeps no state about creates in progress, so it stays
//!   usable.
//! - **A constructor that fails** ends the create the same way: the children built so far are
//!   dropped newest first, then the parent, and the create returns the [`Error`]. So does an
//!   async create whose future is dropped while a constructor is suspended.
//! - **A create too weak for the mods of its type** panics before any mod runs: `Cx::create` of
//!   a type that has a mod that may fail or is async, `Cx::try_create` of one that has an async
//!   mod.
//! - **A panic in a child's destructor** does not disturb the order: the older children are
//!   still dropped newest first, then the parent, while the panic unwinds. If a second
//!   destructor panics during that unwind the process aborts, as it does anywhere in Rust.
//! - **A panic in a hook** ends the emit: the hooks after it do not run. Nothing of `di` is left
//!   in a state that needs repair, and the scope stays usable.
//! - **Going on after a panic** takes [`AssertUnwindSafe`](std::panic::AssertUnwindSafe) around
//!   what runs under `catch_unwind`. Neither a [`Cx`] nor a [`Scope`] is `UnwindSafe`: the
//!   compiler cannot see into the closures a registry keeps or into the children of a scope.
//!   The wrapper asserts that nothing is left broken. For `di` itself the points above say so.
//!   For a child whose hook panicked half way through a change, and for what the registered
//!   closures captured, that is up to the mods.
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
//!   `&Scope`, or with arguments that borrow the scope it is emitted on; `on` or `emit` for an
//!   exclusive event and `on_mut` or `emit_mut` for a shared one, where the error names the
//!   method to use; a parent type that borrows; a constructor or a hook that captures what is
//!   not `Send + Sync`, an `Rc` for one, async constructors included; a scope that is moved to
//!   another thread or shared with one, and the future of [`Cx::create_async`], which holds
//!   one; a constructor for `attach` that returns a `Result` or a future, as [`Child`]
//!   describes; an async closure passed to `attach`; an error of `try_attach` that is not a
//!   `std::error::Error + Send + Sync`; adding, requiring, disabling or replacing a type that
//!   is not a [`Plugin`], where the error says what a plugin is. A scope that is created and
//!   dropped where it stands, as a statement of its own or inside a `Box`, is a warning
//!   (`must_use`); the compiler does not warn for one that is created inside an `Option`.
//! - **What a hook is handed:** the parent, its own child and the arguments of the event.
//!   `di` never hands it the scope. A hook reaches the scope, and through it the children of
//!   other mods, only where something lends it: the arguments of a shared event, or a handle to
//!   the scope that the parent, the child or the app keeps. *Not checked* has what arguments
//!   can lend.
//! - **Checked when registering,** with a panic that is reported at the caller: a second child
//!   of a type for one parent type; a mod of a `Scope<X>` where `X` was meant; a depth limit of
//!   zero; a plugin with fields added twice; a plugin disabled after it ran.
//! - **Checked by [`Builder::build`],** all problems in one sorted list: a required plugin that
//!   was never added or is disabled without a replacement; a disabled plugin that nothing tried
//!   to add; a mod that may fail or is async of a type declared with [`Builder::infallible`].
//!
//! # Not checked
//!
//! - **The depth guard counts along a `Cx`.** A constructor that gets hold of the `Registry`
//!   itself (through a handle it captured or a `static`) and starts again from
//!   [`Registry::cx`], on its own thread or on one it starts, counts from zero again. A cycle
//!   built that way has no end: it overflows the stack, or keeps starting threads. Constructors
//!   and hooks are meant to use the `Cx` they are given.
//! - **Stack per level.** A nested create holds the parent by value on the stack, so the depth
//!   limit protects only parents of moderate size: [`Builder::max_depth`] has the measured
//!   amounts.
//! - **How deep a scope owns.** The limit bounds creates and emits that run inside each other,
//!   not the depth of what a scope owns. A loop that puts the scope it created before into the
//!   next parent builds scopes inside scopes to any depth with no create nested in another.
//!   Dropping the outermost one then recurses once per level, as dropping any list of boxes
//!   does. Measured with Rust 1.100 on x86-64 Windows, a level takes about 60 bytes of stack
//!   in a release build and 300 in an unoptimized one where the parent keeps the earlier
//!   scope, and about 200 to 260 bytes and 1 KiB where a mod moves it into its child.
//! - **What the arguments of an event lend.** `di` never hands a scope to a hook, but the
//!   arguments of a shared event can: with `type Args<'a> = &'a Scope<P>`, or a struct that
//!   has such a field, the emitter lends every hook the scope the event is emitted on. A hook
//!   that is lent it finds the children of all mods with [`Scope::child`] and can emit on the
//!   scope again. Every such emit nests one level, so a hook that does it each time it runs
//!   ends at the depth limit. An exclusive event cannot lend the scope it is emitted on: the
//!   emit borrows that scope exclusively.
//! - **Which registry a scope came from.** [`Cx::emit`] takes the hooks from the registry of
//!   the context. On a scope that another registry created it panics as soon as a hook's child
//!   is not where the context's registry attaches it; if both registries attach the same child
//!   types in the same order, the hooks of the context's registry run. A scope does not need
//!   its registry to stay alive, and what it is used with afterwards is not checked either.
//! - **What is done to the parent through `&mut P`.** Whoever holds the scope, through
//!   `DerefMut`, and every constructor and every hook of an exclusive event, through the
//!   `&mut P` they are lent, can replace the whole parent (`*parent = other`, `mem::swap`). The
//!   children that were built for the old parent stay. A write to a field of the parent emits
//!   nothing.
//! - **Registrations nothing uses.** A mod of a type that is never created through the registry
//!   (a nested parent that a mod builds without [`Cx::create`] is the likely case), a hook for
//!   an event nobody emits and a plugin that nobody adds and nothing requires are all accepted
//!   and do nothing.
//! - **Registrations outside of plugins.** A plugin's `register` called directly, and the
//!   registering methods called by other code, register without a record: the builder does not
//!   know that the plugin ran, a later `add` of it runs it again, its pure patches then apply
//!   twice, and `disable` does not reach it. What they register is reported by its place alone,
//!   and [`Error::registered_by`] is `None` for it.
//! - **Which create a type is created with,** until it is: a parent type whose mods need
//!   [`Cx::try_create`] or [`Cx::create_async`] and that some crate creates with
//!   [`Cx::create`] panics at that create, the first time it runs, unless the type is declared
//!   with [`Builder::infallible`]. A mod that may fail on a nested parent reaches the mod that
//!   creates that parent: that mod has to be registered with `try_attach` and create it with
//!   `try_create`.
//! - **A `Result` or a future that the compiler does not see as one:** inside another type,
//!   or where the child type is a type parameter of a generic function. [`Child`] has the
//!   details.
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
//! - The create it calls binds every mod as well. A crate that creates its parents with
//!   [`Cx::create`] promises mods that cannot fail and are not async, and can say so with
//!   [`Builder::infallible`]; one that creates them with [`Cx::try_create`] returns the
//!   [`Error`] to its callers and lets mods fail; [`Cx::create_async`] also lets them be async.
//!   Moving to a stronger create later changes the signatures of its callers.
//! - Mods take part only where an event is emitted. Behaviour of the same name on the bare
//!   parent would be reached through `Deref` and run without them.
//! - `Scope<P>` is a type of this crate, so the orphan rule keeps the base crate from
//!   implementing `Display`, `PartialEq` or another foreign trait for it. An adapter that holds
//!   `&Scope<P>` and a `Cx` can implement them.
//! - Arguments are lent to every hook as `&mut`: they can lend a buffer and collect owned
//!   results. A hook cannot store a borrow of the parent or of its child in them. Arguments that
//!   only the base crate can construct keep other crates from starting an emit; a hook can
//!   still pass the arguments it was lent on to another scope of the same parent type.
//!   Arguments of a shared event that lend the scope itself give every hook the children of
//!   all mods and the means to emit on that scope again.
//! - A scope has no methods of its own, which is the rule of the standard library for types
//!   that dereference, `Rc` for one: `scope.len()` is the parent's `len`, whatever the parent is
//!   and whatever methods it gains later. So on a scope held by value or through `&mut`,
//!   `scope.clone()` clones the parent alone, without children. Through `&Scope` the same call
//!   copies the reference, as it does for any type that is not `Clone`: write `P::clone(scope)`
//!   there. A method that takes the parent by value needs the parent taken out first, unless
//!   the parent is `Copy`: `Scope::into_parent(scope).finish()`. As with `Rc`, what can
//!   still answer before the parent is a method of a trait that is implemented for the scope,
//!   where that trait is imported: `Debug::fmt`, `Deref::deref` and what the standard library
//!   implements for every type, `Into::into` or `Borrow::borrow`. What a scope does itself is
//!   an associated function: `Scope::child(&scope)`, `Scope::child_mut(&mut scope)`,
//!   `Scope::child_count(&scope)`, `Scope::parts(&mut scope)` and `Scope::into_parent(scope)`.
//!   Events are emitted through the context: `cx.emit::<E>(&scope, &mut args)` and
//!   `cx.emit_mut::<E>(&mut scope, &mut args)`.
//!
//! **A mod crate** exports one plugin: `pub struct XPlugin { .. }`, its configuration as fields,
//! with `impl di::Plugin for XPlugin`, whose `register` takes the fields apart and registers the
//! mods and hooks.
//!
//! - A plugin that builds on another plugin adds it if that one has no fields, and requires it
//!   with [`Builder::require`] if it has: configuration is the app's to give.
//! - Public fields are part of the crate's interface: adding one breaks every app that writes
//!   the struct out. A plugin that expects to grow is `#[non_exhaustive]` with a constructor.
//! - A constructor that returns `()` is a patch, and one that ends in a stray `;` returns `()`:
//!   what it built dies inside it. For a nested parent the compiler warns where the scope is
//!   the whole statement or sits in a `Box`, because [`Scope`] is `must_use`. It does not warn
//!   for a scope inside an `Option`, as in `(..).then(|| cx.create(..));`. A child type of the
//!   mod's own can be marked `must_use` for the same effect.
//! - A constructor that can fail is registered with [`Builder::try_attach`] and returns its
//!   error; one that is async with [`Builder::attach_async`] or, as an impl that holds its
//!   configuration, [`Builder::attach_async_mod`]. A child that is a `Result` or a future is a
//!   compile error with `attach`, so that a failure is not kept as a child by mistake.
//! - A parent type has one child of a type. A mod attaches a type of its own, never a common
//!   one: two crates that both attach a `String` to one parent type cannot be registered
//!   together, and the app that wants both cannot fix that. One of the two crates has to.
//! - A child that is created through [`Cx::create`] is a parent itself, and it has two names.
//!   Its mods register for `T`. In the scope of its own parent it is a `Scope<T>`: that is what
//!   hooks get and what [`Scope::child`] finds, and `Scope::child::<T>` finds nothing. A mod
//!   that attaches one does well to export an accessor that spells the type.
//! - A hook is handed the parent and its own child, never the scope: by itself it cannot read
//!   the child that another mod attached to the same parent and cannot emit on its own parent.
//!   Mods of one parent meet in the parent's fields and in the arguments of its events. If the
//!   arguments of a shared event lend the scope, its hooks can do both after all. An event
//!   does not reach a nested scope by itself; the mod that attached that scope forwards it by
//!   emitting on it.
//! - Constructors and hooks are `Fn + Send + Sync + 'static`. What they capture is
//!   configuration, shared by every parent on every thread that uses the registry, so it cannot
//!   be bound to one thread: a closure that captures an `Rc` or a `Cell` does not compile. A
//!   sink that the closures write to is shared through an `Arc`, with a lock or an atomic
//!   inside, or the closure is given plain data and the constructor builds the `Rc` from it.
//!   State belongs in the child, which is bounded by nothing and holds an `Rc` or a `Cell` as it
//!   likes. What the bound buys: one registry for all threads of an app, each with scopes of
//!   its own, and no lock anywhere.
//! - A child's `Drop` gets the child alone: no parent and no `Cx`, so nothing can be emitted
//!   while a scope is dropped. Teardown that needs the parent or other mods is an event that
//!   the holder emits before it drops the scope; a scope dropped without it skips those hooks.
//! - Constructors and hooks pass on the `Cx` they are given.
//!
//! **The main crate** adds every plugin, locks, and passes a `Cx` to every create and to every
//! behaviour.
//!
//! - Plugins are added in the order in which patches and hooks are to run; a plugin that
//!   another one adds registers where it is first added. Plugins with fields are added by the
//!   app, also those that other plugins require. A missing plugin is silent unless something
//!   requires it; [`Builder::build`] lists what is missing, disabled or declared wrong at once.
//! - A `Cx` borrows the registry and has to come from the registry that created the scope it is
//!   used with. Where no local reference reaches: one struct that owns the registry and the
//!   scopes and takes the context from its own field; an adapter that carries a scope and a
//!   context into a signature that has no room for one; an `Rc<Registry>`, an `Arc<Registry>`
//!   or a registry that is leaked or kept in a `static` (`Cx<'static>`) for callbacks and
//!   threads that have to be `'static`.
//! - Threads share the registry and nothing else. Each takes a `Cx` of the one registry, by
//!   reference inside `std::thread::scope`, through an `Arc` or as a `Cx<'static>`, and creates,
//!   uses and drops its own scopes.
//! - What mods are to see goes through the behaviour of the base crate. A field of the parent
//!   that is written through the scope changes without an event.
//!
//! # Costs
//!
//! Measured with Rust 1.100 in a release build on x86-64 Windows, on one pinned core on which
//! an allocation plus its free takes 19 ns. Counts and sizes are exact. Times are the fastest of
//! 7 runs of a million iterations, in the fastest of eight placements of the stack and the
//! heap; a range is over three or four processes. They say less than their digits: read the
//! times as ratios.
//!
//! - **A scope** is the parent plus 16 bytes, the link to its first child, rounded up to the
//!   alignment of the two, which is 8 bytes unless the parent asks for more: a scope of a `u8`
//!   takes 24 bytes. It allocates nothing itself.
//! - **A parent whose type has no mods, and a patch.** A create looks the type up by `TypeId`,
//!   in the code of the caller. For a type without mods the lookup misses and that is all; a
//!   patch is the lookup and one indirect call. Neither allocates and nothing is stored. On top
//!   of the 10 ns that moving and dropping a 48-byte window take, the miss costs 3 to 6 ns and a
//!   patch 5 to 9 ns; which end of each range it is depends on whether the window was built
//!   earlier or is put together right in front of the create. A parent of 8 bytes pays 1.3 ns
//!   for the miss.
//! - **A child:** its constructor and one allocation, which holds the child and the link to the
//!   next one (16 bytes). A zero-sized child takes that allocation too, and so does a child that
//!   is an `Option` and `None`. A window with one child of 16 bytes takes 37 to 39 ns to create
//!   and drop, the bare window 10 ns.
//! - **The editor example** with its log switched off (a window with a patch, a child, and a
//!   child that is a scope with a child of its own): 5 allocations and 221 bytes, of which 2 and
//!   101 are what the mods would allocate without `di`; 132 to 133 ns to create and drop
//!   against 59 ns written by hand, 2.2 times. The difference is three allocations and about
//!   16 ns.
//! - **A constructor that may fail** costs what an infallible one costs while it succeeds, with
//!   [`Cx::try_create`] as with [`Cx::create`]: nothing more is allocated. A failure allocates
//!   once, the [`Error`] with the constructor's error inside: 56 bytes plus that error, which
//!   is moved in. An [`Error`] is 16 bytes. `Result<Scope<P>, Error>` is the size of the scope
//!   where the parent has a bit pattern it never uses, as a `bool` or a `String` in it has, and
//!   8 bytes larger where it has none: the scope's own spare value marks a scope without
//!   children.
//! - **An async mod** allocates its future once per create, and [`Cx::create_async`] keeps its
//!   own state in the future it returns. It is a separate path: [`Cx::create`] and
//!   [`Cx::try_create`] do not carry it.
//! - **An emit:** one lookup by `TypeId` and one checked downcast to find the event's hooks;
//!   then per hook two indirect calls (the hook, and the type check of its child) and a step
//!   along the chain of children for every child between the previous hook's and its own. An
//!   event without hooks costs the lookup, which misses: 1 ns. With one hook 5.5 ns, with three
//!   11.3 ns: about 2.5 ns for an emit that has hooks and 3 ns for each hook. In the example
//!   one resize plus one rendering, two emits and three hooks, take 16 to 18 ns more than the
//!   same written by hand.
//! - **[`Scope::child`]:** a walk along the chain with one checked downcast per child passed:
//!   1.2 ns for the first child, 2.2 ns for the second. Every downcast is an indirect call, and
//!   among thousands of child types each goes to another target: at 10,000 children the lookup
//!   of the last one takes 14 ns per child passed, 0.14 ms in all.
//! - **Many hooks.** An emit steps past a child that has no hook in 1.5 ns. A hook of each of
//!   10,000 different mods takes 29 ns, ten times what a hook costs among three.
//! - **Dropping a scope with children:** one pass that turns the chain around, then one that
//!   drops: about 1 ns per child on top of dropping the children themselves.
//! - **Registering** the example's four plugins and locking: 17 allocations and 2452 bytes, once.
//! - **Threads.** A create and an emit take no lock and count nothing. Creating and dropping a
//!   parent with one child, and emitting, took the same time whether the threads shared one
//!   registry or had a registry each: within 3% on one to four threads, and on eight within
//!   the tenth by which two runs of the same kind differ there. The editor example's create,
//!   which allocates five blocks, took up to a fifth more or less with a shared registry on
//!   four and on eight threads, in either direction from one run to the next, and two runs
//!   that shared the registry differed by as much. Whether any of that is a cost of sharing,
//!   and not where the system heap puts the blocks, was not told apart.

#![forbid(unsafe_code)]
#![deny(missing_debug_implementations)]

use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::error::Error as StdError;
use std::fmt;
use std::future::Future;
use std::hash::{BuildHasherDefault, Hasher};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::panic::Location;

mod asynchronous;
mod error;
mod plugin;

pub use asynchronous::AsyncMod;
use asynchronous::{AsyncClosure, AsyncRun, ByImpl, TryAsyncClosure};
pub use error::Error;
use error::{Origin, Place};
pub use plugin::Plugin;
use plugin::Plugins;

/// An event whose hooks get shared access to the parent and to their own child.
///
/// The event type is a marker: it is never constructed, it names the parent type whose scopes
/// emit it and the arguments every hook receives. Any crate can define an event for any parent
/// type. Emitted with [`Cx::emit`], through `&Scope`.
///
/// The kind of an event is part of its contract with every mod. A hook of a shared event gets
/// `&` to its child, so a mod that changes its state while this event runs (counts renderings,
/// fills a cache) has to keep that state in a `Cell`; only [`EventMut`] lets it be a plain
/// field. Turning one kind into the other later breaks every hook, `on` to `on_mut`, and every
/// emitter.
///
/// A type that implements both `Event` and [`EventMut`] is two events under one name: `emit`
/// runs the hooks registered with `on`, `emit_mut` those registered with `on_mut`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a shared event",
    label = "`on` and `emit` take a shared event: a type that implements `di::Event`",
    note = "if `{Self}` implements `di::EventMut` it is an exclusive event: register its hooks \
            with `on_mut` and emit it with `emit_mut`"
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
/// Like [`Event`], but emitted with [`Cx::emit_mut`], which needs `&mut Scope`. Its hooks
/// change the parent and their child as plain fields.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an exclusive event",
    label = "`on_mut` and `emit_mut` take an exclusive event: a type that implements \
             `di::EventMut`",
    note = "if `{Self}` implements `di::Event` it is a shared event: register its hooks with \
            `on` and emit it with `emit`"
)]
pub trait EventMut: 'static {
    /// The parent type whose scopes emit this event.
    type Parent: 'static;
    /// What the emitter passes to the hooks, as `&mut`, one after the other.
    type Args<'a>;
}

/// What a constructor may return as its child: any type, except that a `Result` or a future
/// does not compile.
///
/// Every type implements `Child<kind::Value>`. A `Result` also implements
/// `Child<kind::ResultNeedsTryAttach>`, and a type that implements `Future` also
/// `Child<kind::FutureNeedsAttachAsync>`. The registering methods take the kind as a type
/// parameter that the compiler infers, `NotAFutureOrResult`. For a `Result` or a future two
/// kinds fit and the compiler cannot choose, so a constructor that returns one is rejected:
///
/// ```text
/// error[E0283]: type annotations needed
///     builder.attach(|_, _: &mut Window| Connection::open(url));
///             ^^^^^^ cannot infer type of the type parameter `NotAFutureOrResult` declared on
///                    the method `attach`
/// note: multiple `impl`s satisfying `Result<Connection, DbError>: Child<_>` found
/// ```
///
/// A constructor that may fail is registered with [`Builder::try_attach`], an async one with
/// [`Builder::attach_async`]. For an `async` block returned by a closure, stable Rust 1.100
/// words the error as `E0282` and leaves out the note; the type parameter it names is the
/// same.
///
/// The check sees the child type as the constructor returns it. It does not see a `Result` or
/// a future inside another type (`Option<Result<..>>`, a struct with a future field), and it
/// does not see one where the child type is a type parameter of a generic function that
/// forwards the constructor: there the compiler cannot prove that the parameter is a future,
/// so only `kind::Value` fits. A child that is a future or a `Result` on purpose goes into a
/// type of its own.
pub trait Child<Kind> {}

/// The kinds of [`Child`]. They are never constructed; they are named so that the compiler's
/// note lists what it found.
pub mod kind {
    /// Any type: what a child is.
    #[derive(Debug)]
    pub enum Value {}

    /// A `Result`, which is what a constructor that may fail returns: register it with
    /// `Builder::try_attach`.
    #[derive(Debug)]
    pub enum ResultNeedsTryAttach {}

    /// A future, which is what an async constructor returns: register it with
    /// `Builder::attach_async`, or `Builder::try_attach_async` if it may fail.
    #[derive(Debug)]
    pub enum FutureNeedsAttachAsync {}
}

impl<T> Child<kind::Value> for T {}

impl<T, E> Child<kind::ResultNeedsTryAttach> for Result<T, E> {}

impl<T: Future> Child<kind::FutureNeedsAttachAsync> for T {}

/// The registration phase: collects mods and hooks, then turns into a [`Registry`].
pub struct Builder {
    tables: Tables,
    /// For each `(parent, child)` type pair that has a mod: where that mod was attached and the
    /// type of its constructor. A second mod of the pair is rejected, and reported with both.
    attached: HashMap<(TypeId, TypeId), (Place, TypeId)>,
    max_depth: u32,
    /// The parent types declared with [`Builder::infallible`], checked by [`Builder::build`].
    declared: Vec<Declared>,
    /// The plugins that were added, disabled and required, and the one registering now.
    plugins: Plugins,
}

/// A parent type declared to be created with [`Cx::create`]: where, and the check of its mods.
struct Declared {
    site: Place,
    check: fn(&Tables) -> Option<(&'static str, Origin)>,
}

impl Builder {
    /// A builder without registrations, with the default depth limit.
    pub fn new() -> Builder {
        Builder {
            tables: Tables::default(),
            attached: HashMap::new(),
            max_depth: 64,
            declared: Vec::new(),
            plugins: Plugins::default(),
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
    /// The constructor is `Send + Sync`, because the registry it goes into is shared by every
    /// thread that creates through it: it cannot capture an `Rc` or a `Cell`. What it shares
    /// with other closures goes into an `Arc`, with a lock or an atomic inside; or it captures
    /// plain data and builds the `Rc` when it runs. Neither `P` nor the child `C` is bounded
    /// beyond what [`Child`] rules out: state belongs in the child.
    ///
    /// A [`Plugin`] calls this in its `register`, and what it registers there carries the
    /// plugin's type name next to the place of the call. Called outside of any plugin, by the
    /// app for a mod of its own, the registration is reported by its place alone.
    ///
    /// # Compile errors
    ///
    /// A constructor that returns a `Result` or a future: `C` would fit two kinds of [`Child`],
    /// and the compiler cannot infer `NotAFutureOrResult`. Register it with
    /// [`Builder::try_attach`] or [`Builder::attach_async`].
    ///
    /// # Panics
    ///
    /// Both panics are reported at the caller: at the `attach` call inside a plugin, or at the
    /// caller of a registration function that is `#[track_caller]` itself.
    ///
    /// - If a child of type `C` is already attached to `P`. The message names the place of the
    ///   first registration and of this one, and tells two causes apart by the type of the
    ///   constructor. The same constructor again is one registration that ran twice: run it
    ///   once. Another constructor is a second mod that attaches the same type: a mod attaches a
    ///   type of its own. Every closure and every function has a type of its own. Constructors
    ///   that are passed as function pointers or as boxed closures of one signature share a
    ///   type, and so does one function that two mods pass, a constructor that a crate exports
    ///   for both: those are taken for the same constructor.
    /// - If `P` is a [`Scope`]. Mods are registered for the type that is passed to
    ///   [`Cx::create`]; a mod of `Scope<X>`, which compiles because a scope dereferences to its
    ///   parent, would never run. A scope that is to have mods of its own goes into a type of
    ///   its own.
    #[track_caller]
    pub fn attach<P, C, F, NotAFutureOrResult>(&mut self, constructor: F) -> Attached<'_, P, C>
    where
        P: 'static,
        C: Child<NotAFutureOrResult> + 'static,
        F: Fn(Cx<'_>, &mut P) -> C + Send + Sync + 'static,
    {
        // The closure captures the constructor alone, so a constructor without captures is
        // registered without an allocation.
        let run: SyncMod<P> = Box::new(move |cx, parent| Ok(link(constructor(cx, parent))));
        self.attached::<P, C, F>(Mod::Sync(run), Kind::Plain)
    }

    /// Registers a mod of `P` whose constructor may fail.
    ///
    /// As [`Builder::attach`], except that a constructor that returns `Err` ends the create
    /// that ran it: the children built so far are dropped newest first, then the parent, and
    /// the caller of [`Cx::try_create`] or [`Cx::create_async`] gets an [`Error`] that holds
    /// this error. A parent type with such a mod cannot be created with [`Cx::create`].
    ///
    /// The error is any `std::error::Error + Send + Sync + 'static`, an [`Error`] of a nested
    /// create too, so that `cx.try_create(..)?` works inside the constructor; a closure that
    /// uses `?` names its error type where nothing else does, as in `Ok::<_, MyError>(..)`,
    /// since `?` converts and leaves it open. Nothing is
    /// allocated unless the constructor fails. `C` is checked as for [`Builder::attach`]: a
    /// `Result` or a future inside the `Ok` does not compile.
    ///
    /// # Panics
    ///
    /// As [`Builder::attach`].
    #[track_caller]
    pub fn try_attach<P, C, E, F, NotAFutureOrResult>(
        &mut self,
        constructor: F,
    ) -> Attached<'_, P, C>
    where
        P: 'static,
        C: Child<NotAFutureOrResult> + 'static,
        E: StdError + Send + Sync + 'static,
        F: Fn(Cx<'_>, &mut P) -> Result<C, E> + Send + Sync + 'static,
    {
        let site = self.place();
        let run: SyncMod<P> = Box::new(move |cx, parent| match constructor(cx, parent) {
            Ok(child) => Ok(link(child)),
            Err(error) => Err(Error::new::<P, C, E>(error, site)),
        });
        self.attached::<P, C, F>(Mod::Sync(run), Kind::Fallible)
    }

    /// Registers a mod of `P` whose constructor is an async closure. A parent type with such a
    /// mod is created with [`Cx::create_async`]; each run of the constructor boxes one future.
    ///
    /// The closure is `Send + Sync`, as every constructor is. The future it returns is not
    /// bounded: it runs inside the future of [`Cx::create_async`], which holds the scope being
    /// built and is therefore never `Send`. A closure that returns a `Result` does not compile
    /// here: it belongs to [`Builder::try_attach_async`].
    ///
    /// # Panics
    ///
    /// As [`Builder::attach`].
    #[track_caller]
    pub fn attach_async<P, C, F, NotAFutureOrResult>(
        &mut self,
        constructor: F,
    ) -> Attached<'_, P, C>
    where
        P: 'static,
        C: Child<NotAFutureOrResult> + 'static,
        F: AsyncFn(Cx<'_>, &mut P) -> C + Send + Sync + 'static,
    {
        let run = AsyncClosure {
            constructor,
            types: PhantomData::<fn() -> C>,
        };
        self.attached::<P, C, F>(Mod::Async(Box::new(run)), Kind::Async)
    }

    /// Registers a mod of `P` whose constructor is an async closure that may fail: the
    /// combination of [`Builder::try_attach`] and [`Builder::attach_async`].
    ///
    /// # Panics
    ///
    /// As [`Builder::attach`].
    #[track_caller]
    pub fn try_attach_async<P, C, E, F, NotAFutureOrResult>(
        &mut self,
        constructor: F,
    ) -> Attached<'_, P, C>
    where
        P: 'static,
        C: Child<NotAFutureOrResult> + 'static,
        E: StdError + Send + Sync + 'static,
        F: AsyncFn(Cx<'_>, &mut P) -> Result<C, E> + Send + Sync + 'static,
    {
        let run = TryAsyncClosure {
            constructor,
            site: self.place(),
            types: PhantomData::<fn() -> (C, E)>,
        };
        self.attached::<P, C, F>(Mod::Async(Box::new(run)), Kind::Async)
    }

    /// Registers a mod of `P` written as a type that implements [`AsyncMod`]: the form of an
    /// async constructor whose future is written as an `async fn` of an impl, with the mod's
    /// configuration in the fields of the value. Each create boxes one future, as for
    /// [`Builder::attach_async`].
    ///
    /// # Panics
    ///
    /// As [`Builder::attach`].
    #[track_caller]
    pub fn attach_async_mod<P, M, NotAFutureOrResult>(
        &mut self,
        constructor: M,
    ) -> Attached<'_, P, M::Child>
    where
        P: 'static,
        M: AsyncMod<P>,
        M::Child: Child<NotAFutureOrResult>,
    {
        let run = ByImpl(constructor, self.place());
        self.attached::<P, M::Child, M>(Mod::Async(Box::new(run)), Kind::Async)
    }

    /// Declares that `P` is created with [`Cx::create`]: [`Builder::build`] then rejects a mod
    /// of `P` that may fail or is async, instead of the first create panicking. Meant for the
    /// crate that creates `P` that way, or for the app on its behalf.
    ///
    /// `build` cannot see who calls which create, so without this declaration such a mod is
    /// found at the first `Cx::create` of `P`, when it runs.
    #[track_caller]
    pub fn infallible<P: 'static>(&mut self) {
        self.declared.push(Declared {
            site: self.place(),
            check: needs_more_than_create::<P>,
        });
    }

    /// Where the caller is, and the plugin that is registering, if any.
    #[track_caller]
    fn place(&self) -> Place {
        Place {
            site: Location::caller(),
            by: self.plugins.running,
        }
    }

    /// What every kind of `attach` shares.
    #[track_caller]
    fn attached<P: 'static, C: 'static, F: 'static>(
        &mut self,
        run: Mod<P>,
        kind: Kind,
    ) -> Attached<'_, P, C> {
        let child = if is_unit::<C>() {
            None
        } else {
            Some((TypeId::of::<C>(), type_name::<C>(), TypeId::of::<F>()))
        };
        let slot = self.push_mod(child, run, kind, type_name::<C>());
        Attached {
            builder: self,
            slot,
            types: PhantomData,
        }
    }

    /// The part of [`Builder::attach`] that is the same for every child type and constructor of
    /// one parent type, kept out of line so that it is compiled once per parent type. `child` is
    /// what the mod keeps, if it keeps anything: the type, its name, and the type of the
    /// constructor. Returns the slot of the child.
    #[inline(never)]
    #[track_caller]
    fn push_mod<P: 'static>(
        &mut self,
        child: Option<(TypeId, &'static str, TypeId)>,
        run: Mod<P>,
        kind: Kind,
        child_name: &'static str,
    ) -> Option<u32> {
        if is_scope_name(type_name::<P>()) {
            mod_of_a_scope(type_name::<P>());
        }
        let here = self.place();
        if let Some((id, name, constructor)) = child {
            // The first registration stays the one on record, also for a caller that catches
            // the panic and goes on.
            match self.attached.entry((TypeId::of::<P>(), id)) {
                Entry::Occupied(first) => {
                    let (place, registered) = *first.get();
                    let same_constructor = registered == constructor;
                    already_attached(name, type_name::<P>(), place, here, same_constructor)
                }
                Entry::Vacant(free) => free.insert((here, constructor)),
            };
        }
        let origin = Origin {
            child: child_name,
            site: here,
        };
        let mods = self.table_mut::<Mods<P>>();
        match kind {
            Kind::Plain => {}
            Kind::Fallible => {
                mods.fallible.get_or_insert(origin);
            }
            Kind::Async => {
                mods.asynchronous.get_or_insert(origin);
            }
        }
        mods.run.push(run);
        let slot = child.map(|_| mods.slots);
        mods.slots += u32::from(slot.is_some());
        slot
    }

    /// Registers a hook for the shared event `E` that has no child of its own: whenever a scope
    /// of `E::Parent` emits `E`, `hook` gets the parent and the arguments. For a hook that also
    /// gets its mod's child, see [`Attached::on`].
    ///
    /// The hook is `Send + Sync`, like every closure a registry keeps; [`Attached::on`] says
    /// what that rules out and what to do instead.
    pub fn on<E: Event>(
        &mut self,
        hook: impl Fn(Cx<'_>, &E::Parent, &mut E::Args<'_>) + Send + Sync + 'static,
    ) {
        let call = Box::new(
            move |cx: Cx<'_>, parent: &E::Parent, _: &dyn Any, args: &mut E::Args<'_>| {
                hook(cx, parent, args)
            },
        );
        let hooks = self.table_mut::<SharedHooks<E>>();
        hooks.0.push(Hook { slot: None, call });
    }

    /// Registers a hook for the exclusive event `E` that has no child of its own. For a hook
    /// that also gets its mod's child, see [`Attached::on_mut`].
    ///
    /// The hook is `Send + Sync`, as for [`Attached::on`].
    pub fn on_mut<E: EventMut>(
        &mut self,
        hook: impl Fn(Cx<'_>, &mut E::Parent, &mut E::Args<'_>) + Send + Sync + 'static,
    ) {
        let call = Box::new(
            move |cx: Cx<'_>, parent: &mut E::Parent, _: &mut dyn Any, args: &mut E::Args<'_>| {
                hook(cx, parent, args)
            },
        );
        let hooks = self.table_mut::<ExclusiveHooks<E>>();
        hooks.0.push(Hook { slot: None, call });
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
    /// result. Measured with Rust 1.100 on x86-64 Windows, one level takes
    ///
    /// - with cargo's default release profile about 2 times the size of the parent plus
    ///   0.5 KiB, and with `codegen-units = 1` about 3 times the size of the parent,
    /// - in an unoptimized build up to 6 times the size of the parent plus 1.5 KiB.
    ///
    /// On a 1 MiB stack the default limit is therefore reached before the stack ends for parents
    /// of up to about 7.8 KiB with the default release profile, 5.2 KiB with
    /// `codegen-units = 1` and 2.5 KiB in an unoptimized build. With parents of 8 KiB that stack
    /// overflows before the limit is reached: at about 60 nested creates with the default
    /// release profile, about 40 with `codegen-units = 1` and about 20 unoptimized. A parent
    /// that large should keep its bulk behind a pointer, or the limit should be lowered to what
    /// the stack holds.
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
    ///
    /// # Panics
    ///
    /// If what was declared does not add up, with one message that lists every problem, sorted:
    ///
    /// - a plugin that is required with [`Builder::require`] but was never added, or is disabled
    ///   and not replaced;
    /// - a plugin that is disabled but that nothing tried to add;
    /// - a parent type declared with [`Builder::infallible`] that has a mod that may fail or is
    ///   async.
    ///
    /// Each problem names the places involved and the plugins that registered them.
    #[must_use = "the registry is what creates; dropping it drops every registration"]
    #[track_caller]
    pub fn build(self) -> Registry {
        let mut problems: Vec<String> = self
            .declared
            .iter()
            .filter_map(|declared| {
                let (parent, origin) = (declared.check)(&self.tables)?;
                Some(format!(
                    "`{parent}` is declared at {} to be created with `Cx::create`, but {} \
                     registered at {} needs `Cx::try_create` or `Cx::create_async`",
                    declared.site,
                    origin.describe(),
                    origin.site,
                ))
            })
            .collect();
        self.plugins.check(&mut problems);
        problems.sort();
        if !problems.is_empty() {
            rejected(&problems);
        }
        Registry {
            tables: self.tables,
            max_depth: self.max_depth,
        }
    }

    /// The table of type `T`, created empty on first use. Out of line: one copy per table,
    /// however many mods and hooks register in it.
    #[inline(never)]
    fn table_mut<T: Default + Send + Sync + 'static>(&mut self) -> &mut T {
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
        f.debug_struct("Builder")
            .field("max_depth", &self.max_depth)
            .finish_non_exhaustive()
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
    ///
    /// The hook is `Send + Sync`, like every closure a registry keeps: it cannot capture an
    /// `Rc` or a `Cell`. What it changes is in its child, in the parent or in the arguments; a
    /// sink that it shares with other closures is an `Arc` with a lock or an atomic inside.
    pub fn on<E>(
        self,
        hook: impl Fn(Cx<'_>, &P, &C, &mut E::Args<'_>) + Send + Sync + 'static,
    ) -> Self
    where
        E: Event<Parent = P>,
    {
        let call = Box::new(
            move |cx: Cx<'_>, parent: &P, child: &dyn Any, args: &mut E::Args<'_>| {
                // The child in this mod's slot is a `C` in every scope this registry created.
                let Some(child) = child.downcast_ref::<C>() else {
                    foreign_scope(type_name::<P>(), type_name::<C>())
                };
                hook(cx, parent, child, args)
            },
        );
        let hooks = self.builder.table_mut::<SharedHooks<E>>();
        hooks.0.push(Hook {
            slot: self.slot,
            call,
        });
        self
    }

    /// Registers a hook for the exclusive event `E`: whenever a scope of `P` emits `E`, `hook`
    /// gets the parent and this mod's child, both mutable, and the arguments.
    ///
    /// `E` must be an event of `P`; an event of another parent type does not compile. The hook
    /// is `Send + Sync`, as for [`Attached::on`].
    pub fn on_mut<E>(
        self,
        hook: impl Fn(Cx<'_>, &mut P, &mut C, &mut E::Args<'_>) + Send + Sync + 'static,
    ) -> Self
    where
        E: EventMut<Parent = P>,
    {
        let call = Box::new(
            move |cx: Cx<'_>, parent: &mut P, child: &mut dyn Any, args: &mut E::Args<'_>| {
                let Some(child) = child.downcast_mut::<C>() else {
                    foreign_scope(type_name::<P>(), type_name::<C>())
                };
                hook(cx, parent, child, args)
            },
        );
        let hooks = self.builder.table_mut::<ExclusiveHooks<E>>();
        hooks.0.push(Hook {
            slot: self.slot,
            call,
        });
        self
    }
}

impl<P, C> fmt::Debug for Attached<'_, P, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attached")
            .field("parent", &type_name::<P>())
            .field("child", &type_name::<C>())
            .finish_non_exhaustive()
    }
}

/// The create phase: the mods of every parent type and the hooks of every event, fixed.
///
/// It has no method that registers, and nothing in it changes when it is used. Share it any way
/// a plain value can be shared: by reference, in an `Rc` or an `Arc`, in a `static`, or leaked.
/// It is `Send + Sync`, so several threads can create and emit through one registry at the same
/// time; each keeps the scopes it creates.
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
        Cx {
            registry: self,
            depth: 0,
        }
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
        f.debug_struct("Registry")
            .field("max_depth", &self.max_depth)
            .finish_non_exhaustive()
    }
}

/// What creates and emits: the registry, and how deep the current create or emit is nested in
/// others. Passed by value to every constructor and hook, which pass it on.
///
/// It is `Copy`, and `Send + Sync` like the registry it borrows: a thread that is to have scopes
/// of its own is given a context.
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
    /// - If `P` has mods and this create is already nested [`Builder::max_depth`] levels deep.
    ///   That is where a mod that creates its own parent type again, without an end, arrives.
    /// - If `P` has a mod that may fail or is async, before any mod runs. The message names the
    ///   mod and the create to use. [`Builder::infallible`] reports the same at `build`.
    // Inlined, so that for a type without mods the caller pays a lookup that misses and no call.
    #[inline]
    #[track_caller]
    pub fn create<P: 'static>(self, parent: P) -> Scope<P> {
        let mut scope = Scope {
            children: Chain { oldest: None },
            parent,
        };
        if let Some(mods) = self.registry.table::<Mods<P>>() {
            self.run_infallible(mods, &mut scope);
        }
        scope
    }

    /// The part of [`Cx::create`] for a type that has mods: checks that none of them may fail
    /// or is async, then runs them.
    #[track_caller]
    fn run_infallible<P: 'static>(self, mods: &Mods<P>, scope: &mut Scope<P>) {
        if let Some(origin) = mods.asynchronous.or(mods.fallible) {
            too_weak("Cx::create", type_name::<P>(), origin);
        }
        if let Err(error) = self.run_mods(mods, scope) {
            unreachable!("di: no mod of this type can fail, yet one did: {error}");
        }
    }

    /// As [`Cx::create`], for a parent type that may have mods that fail. When one fails, the
    /// children built so far are dropped newest first, then the parent, and the error is
    /// returned.
    ///
    /// A create that succeeds allocates nothing more than [`Cx::create`] does.
    ///
    /// # Panics
    ///
    /// As [`Cx::create`]; and if `P` has an async mod, which needs [`Cx::create_async`].
    #[inline]
    #[track_caller]
    pub fn try_create<P: 'static>(self, parent: P) -> Result<Scope<P>, Error> {
        let mut scope = Scope {
            children: Chain { oldest: None },
            parent,
        };
        if let Some(mods) = self.registry.table::<Mods<P>>() {
            if let Some(origin) = mods.asynchronous {
                too_weak("Cx::try_create", type_name::<P>(), origin);
            }
            self.run_mods(mods, &mut scope)?;
        }
        Ok(scope)
    }

    /// Runs `mods`, none of which is async, on the parent of `scope` and appends their children
    /// to it.
    ///
    /// The scope owns every child from the moment it exists, so when a constructor panics the
    /// caller's unwind drops the scope like a finished one: children newest first, then the
    /// parent. A constructor that fails takes the same way through the caller's early return.
    fn run_mods<P: 'static>(self, mods: &Mods<P>, scope: &mut Scope<P>) -> Result<(), Error> {
        let cx = self.nested("creating", type_name::<P>);
        // A cursor on the last link: appending does not walk the chain.
        let mut tail = &mut scope.children.oldest;
        for run in &mods.run {
            let Mod::Sync(run) = run else {
                unreachable!("di: the caller checked that no mod is async")
            };
            if let Some(node) = run(cx, &mut scope.parent)? {
                tail = &mut tail.insert(node).next;
            }
        }
        Ok(())
    }

    /// As [`Cx::try_create`], for a parent type that may have async mods: runs the mods in
    /// registration order and awaits each async one before the next mod runs.
    ///
    /// Dropping the future while a constructor is suspended drops the children built so far,
    /// newest first, then the parent. The future is not `Send`: it holds the scope it builds.
    pub async fn create_async<P: 'static>(self, parent: P) -> Result<Scope<P>, Error> {
        let mut scope = Scope {
            children: Chain { oldest: None },
            parent,
        };
        if let Some(mods) = self.registry.table::<Mods<P>>() {
            let cx = self.nested("creating", type_name::<P>);
            let mut tail = &mut scope.children.oldest;
            for run in &mods.run {
                let link = match run {
                    Mod::Sync(run) => run(cx, &mut scope.parent)?,
                    Mod::Async(run) => run.run(cx, &mut scope.parent).await?,
                };
                if let Some(node) = link {
                    tail = &mut tail.insert(node).next;
                }
            }
        }
        Ok(scope)
    }

    /// Runs the hooks registered for the shared event `E` on `scope`, in registration order.
    /// Each gets the parent, its own child and `args`.
    ///
    /// A hook is not handed the scope. It can emit on it again only where something lends it
    /// the scope, `args` or a handle that the parent, the child or the app keeps, and each
    /// such emit nests one more level. It may create and use other scopes through the `Cx` it
    /// receives.
    ///
    /// # Panics
    ///
    /// - If `E` has hooks and this emit is already nested [`Builder::max_depth`] levels deep.
    /// - If `scope` was created through another registry than the one of this context and a
    ///   hook's child is not where this registry attaches it.
    // Inlined, so that for an event without hooks the caller pays a lookup that misses and no
    // call.
    #[inline]
    pub fn emit<E: Event>(self, scope: &Scope<E::Parent>, args: &mut E::Args<'_>) {
        if let Some(hooks) = self.registry.table::<SharedHooks<E>>() {
            self.run_shared(hooks, scope, args);
        }
    }

    fn run_shared<E: Event>(
        self,
        hooks: &SharedHooks<E>,
        scope: &Scope<E::Parent>,
        args: &mut E::Args<'_>,
    ) {
        let cx = self.nested("emitting", type_name::<E>);
        // `node` is the child in slot `at`. Hooks are registered in the order of their mods, so
        // their slots only grow and one pass along the chain serves them all.
        let mut node = scope.children.oldest.as_deref();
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
            (hook.call)(cx, &scope.parent, child, args);
        }
    }

    /// Runs the hooks registered for the exclusive event `E` on `scope`, in registration order.
    /// Each gets the parent and its own child, both mutable, and `args`.
    ///
    /// The scope is borrowed exclusively while the hooks run, so `args` cannot lend it to them:
    /// the hooks of an exclusive event do not get at the scope they run for.
    ///
    /// # Panics
    ///
    /// As [`Cx::emit`].
    #[inline]
    pub fn emit_mut<E: EventMut>(self, scope: &mut Scope<E::Parent>, args: &mut E::Args<'_>) {
        if let Some(hooks) = self.registry.table::<ExclusiveHooks<E>>() {
            self.run_exclusive(hooks, scope, args);
        }
    }

    fn run_exclusive<E: EventMut>(
        self,
        hooks: &ExclusiveHooks<E>,
        scope: &mut Scope<E::Parent>,
        args: &mut E::Args<'_>,
    ) {
        let cx = self.nested("emitting", type_name::<E>);
        // What a hook without a child is lent in its place.
        let mut unit = ();
        // `link` is the link to the child in slot `at`; see `run_shared`.
        let mut link = &mut scope.children.oldest;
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
            (hook.call)(cx, &mut scope.parent, child, args);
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
        Cx {
            registry: self.registry,
            depth: self.depth + 1,
        }
    }
}

impl fmt::Debug for Cx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cx")
            .field("depth", &self.depth)
            .finish_non_exhaustive()
    }
}

/// A parent together with the children its mods attached to it.
///
/// Dereferences to the parent. Like `Rc`, it has no methods of its own, so that none can hide a
/// method of the parent: what a scope does itself is an associated function, called as
/// `Scope::child(&scope)`. Events are emitted on it through the context, with [`Cx::emit`] and
/// [`Cx::emit_mut`].
///
/// Dropping the scope drops the children, newest first, and then the parent.
///
/// A scope is neither `Send` nor `Sync`, whatever `P` is: its children are kept without bounds,
/// so it stays on the thread that created it.
///
/// ```
/// use di::{Builder, Scope};
///
/// let mut builder = Builder::new();
/// builder.attach(|_, text: &mut String| text.len());
/// let registry = builder.build();
/// let mut scope = registry.cx().create(String::from("four"));
///
/// // A method call reaches the parent.
/// scope.push('!');
/// assert_eq!(scope.len(), 5);
/// // What the scope does itself is an associated function.
/// assert_eq!(Scope::child::<usize>(&scope), Some(&4));
/// assert_eq!(Scope::child_count(&scope), 1);
/// assert_eq!(Scope::into_parent(scope), "four!");
/// ```
#[must_use = "a scope that is not kept drops its parent and its children at once"]
pub struct Scope<P> {
    // Field order is drop order: the children go before the parent.
    children: Chain,
    parent: P,
}

// Every function here takes the scope as `this`, not as `self`: it is called as
// `Scope::child(&scope)`, and `scope.child()` stays free for a method of the parent.
impl<P> Scope<P> {
    /// The child of type `C`, if a mod attached one: `Scope::child::<C>(&scope)`.
    pub fn child<C: 'static>(this: &Self) -> Option<&C> {
        this.children.get()
    }

    /// The child of type `C`, mutable: `Scope::child_mut::<C>(&mut scope)`.
    pub fn child_mut<C: 'static>(this: &mut Self) -> Option<&mut C> {
        this.children.get_mut()
    }

    /// How many children this scope holds: `Scope::child_count(&scope)`. Pure patches leave
    /// none.
    pub fn child_count(this: &Self) -> usize {
        this.children.len()
    }

    /// The parent and the children, both mutable at once: `Scope::parts(&mut scope)`.
    pub fn parts(this: &mut Self) -> (&mut P, Children<'_>) {
        let children = Children {
            chain: &mut this.children,
        };
        (&mut this.parent, children)
    }

    /// Drops the children, newest first, and returns the parent as the mods left it: what they
    /// changed in it stays changed, and nothing of them is in it. Called as
    /// `Scope::into_parent(scope)`.
    ///
    /// A parent that is created again afterwards gets every mod again, and a patch that adds
    /// to what it finds has then added twice.
    pub fn into_parent(this: Self) -> P {
        let Scope { children, parent } = this;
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

impl<P: fmt::Debug> fmt::Debug for Scope<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scope")
            .field("parent", &self.parent)
            .field("children", &self.children.len())
            .finish()
    }
}

/// The children of a scope, lent next to its parent by [`Scope::parts`].
///
/// What [`get`](Children::get) and [`get_mut`](Children::get_mut) return borrows from this
/// handle, not from the scope: a child found here can be used next to the parent where
/// `Scope::parts` was called, but it cannot be returned from that function together with the
/// parent.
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

impl fmt::Debug for Children<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Children")
            .field("len", &self.len())
            .finish()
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

/// Boxes a child as a link of a chain, or returns `None` for the `()` of a pure patch.
/// `is_unit` is a constant of each instance.
fn link<C: 'static>(child: C) -> Link {
    if is_unit::<C>() {
        return None;
    }
    Some(node(child))
}

/// One registered sync mod of `P` in erased form: runs the constructor and boxes its child, or
/// returns `None` for a pure patch. `Send + Sync`, like everything a registry keeps; what it
/// returns stays on the thread it was built on.
type SyncMod<P> = Box<dyn Fn(Cx<'_>, &mut P) -> Result<Link, Error> + Send + Sync>;

/// A registered mod of `P`.
enum Mod<P> {
    Sync(SyncMod<P>),
    Async(Box<dyn AsyncRun<P>>),
}

/// What a create of its parent type has to be able to do for a mod.
#[derive(Clone, Copy)]
enum Kind {
    Plain,
    Fallible,
    Async,
}

/// The mods of `P`, in registration order.
struct Mods<P> {
    run: Vec<Mod<P>>,
    /// How many of them keep a child: the slot of the next child.
    slots: u32,
    /// The first of them that may fail, and the first that is async.
    fallible: Option<Origin>,
    asynchronous: Option<Origin>,
}

impl<P> Default for Mods<P> {
    fn default() -> Self {
        Mods {
            run: Vec::new(),
            slots: 0,
            fallible: None,
            asynchronous: None,
        }
    }
}

/// The check behind [`Builder::infallible`]: the first mod of `P` that `Cx::create` cannot run.
fn needs_more_than_create<P: 'static>(tables: &Tables) -> Option<(&'static str, Origin)> {
    let mods: &Mods<P> = tables.get(&TypeId::of::<Mods<P>>())?.downcast_ref()?;
    Some((type_name::<P>(), mods.asynchronous.or(mods.fallible)?))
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
type SharedCall<E> =
    dyn Fn(Cx<'_>, &<E as Event>::Parent, &dyn Any, &mut <E as Event>::Args<'_>) + Send + Sync;

/// A hook of the exclusive event `E` in erased form.
type ExclusiveCall<E> = dyn Fn(Cx<'_>, &mut <E as EventMut>::Parent, &mut dyn Any, &mut <E as EventMut>::Args<'_>)
    + Send
    + Sync;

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
/// parent type, a `SharedHooks<E>` or `ExclusiveHooks<E>` per event. The tables are
/// `Send + Sync`, which is what lets threads share a registry.
type Tables = Map<Box<dyn Any + Send + Sync>>;

/// A map keyed by `TypeId`.
type Map<V> = HashMap<TypeId, V, BuildHasherDefault<IdHasher>>;

/// Passes the 64 bits that `TypeId` feeds to its hasher straight through: they are a hash
/// already.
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
    type_name::<Scope<()>>()
        .strip_suffix("()>")
        .is_some_and(|scope| name.starts_with(scope))
}

/// Reports a second mod that attaches `child` to `parent`. `same_constructor` says whether it
/// has the constructor of the first one, which is what tells one registration that ran twice
/// from two mods; whether the two report one place only decides how the places are named.
#[cold]
#[inline(never)]
#[track_caller]
fn already_attached(
    child: &str,
    parent: &str,
    first: Place,
    again: Place,
    same_constructor: bool,
) -> ! {
    match (same_constructor, first.site == again.site) {
        (true, true) => {
            let at = if first.by == again.by {
                format!("at {first}")
            } else {
                format!("first at {first}, again at {again}")
            };
            panic!(
                "di: `{child}` is already attached to `{parent}` by this same call, {at}: the \
                 call ran twice, in a loop or because the registration around it ran twice. A \
                 plugin that is added with `Builder::add` runs once, but its `register` called \
                 directly runs again; a registration function runs as often as it is called \
                 (`#[track_caller]` on it makes this message name the places that called it)"
            )
        }
        (true, false) => panic!(
            "di: `{child}` is already attached to `{parent}`: first at {first}, again at \
             {again}; both with the same constructor, as when one registration runs twice: run \
             it once"
        ),
        (false, true) => panic!(
            "di: `{child}` is already attached to `{parent}` by another constructor that reports \
             the same place, {first}. One place stands for two constructors where two `attach` \
             calls report it (both in one `#[track_caller]` registration function, or both \
             reached through one macro call) or where one `attach` call registers different \
             constructors (it is passed them, or it is in a generic function that ran for \
             different types). A parent type has one child of a type, so every mod attaches a \
             type of its own"
        ),
        (false, false) => panic!(
            "di: `{child}` is already attached to `{parent}`: first at {first}, again at \
             {again}; a parent type has one child of a type, so every mod attaches a type of its \
             own"
        ),
    }
}

#[cold]
#[inline(never)]
#[track_caller]
fn mod_of_a_scope(scope: &str) -> ! {
    panic!(
        "di: a mod of `{scope}` would never run: mods are registered for the type that is passed \
         to `Cx::create`, which is the parent type and not its scope"
    )
}

#[cold]
#[inline(never)]
#[track_caller]
fn no_levels() -> ! {
    panic!(
        "di: Builder::max_depth(0) would make every create of a type that has mods and every \
         emit of an event that has hooks panic; 1 allows them and forbids nesting one in \
         another, u32::MAX sets no limit"
    )
}

#[cold]
#[inline(never)]
fn too_deep(doing: &str, name: &str, depth: u32) -> ! {
    panic!(
        "di: {doing} `{name}` inside {depth} nested creates and emits, the limit set by \
         Builder::max_depth; a constructor or hook that does this every time it runs never \
         finishes"
    )
}

#[cold]
#[inline(never)]
fn foreign_scope(parent: &str, child: &str) -> ! {
    panic!(
        "di: this scope of `{parent}` has no `{child}` where the registry of this Cx attaches \
         one; the scope was created through another registry"
    )
}

#[cold]
#[inline(never)]
#[track_caller]
fn too_weak(create: &str, parent: &str, origin: Origin) -> ! {
    let better = if create == "Cx::create" {
        "`Cx::try_create`, or `Cx::create_async` if one of them is async"
    } else {
        "`Cx::create_async`"
    };
    panic!(
        "di: `{create}` cannot create `{parent}`: {} registered at {} {}; create `{parent}` with \
         {better}",
        origin.describe(),
        origin.site,
        if create == "Cx::create" {
            "may fail or is async"
        } else {
            "is async"
        },
    )
}

#[cold]
#[inline(never)]
#[track_caller]
fn rejected(problems: &[String]) -> ! {
    panic!(
        "di: the registry cannot be built:\n- {}",
        problems.join("\n- ")
    )
}

/// The example in `README.md`, compiled and run with the doc tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}

#[cfg(test)]
mod tests;
