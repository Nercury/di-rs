//! Research build `attach-static`: mods that ride along with a parent, composed at compile time.
//!
//! A *mod* is created because its parent is created, may patch the parent while it is created,
//! rides along with it and dies with it. Here the set of mods is a type. There is no runtime
//! registry, no `TypeId`, no boxing and no `dyn`: a parent with its mods is a plain struct whose
//! children are stored inline, and the compiler sees every call. The crate is `no_std`, uses no
//! allocator and no `unsafe`.
//!
//! # The three roles
//!
//! ```
//! use di::{Attach, Create, Mod, Parent, Registry, Scope};
//!
//! // A core crate defines a parent type and declares it. It knows no mod.
//! pub struct Window { pub title: String }
//! pub fn register_core() -> Parent<Window> { di::parent() }
//! pub fn open_window<C, I>(cx: &C, title: &str) -> Scope<Window, C::Children>
//! where
//!     C: Create<Window, I>,
//! {
//!     cx.create(Window { title: title.to_string() })
//! }
//!
//! // A mod crate depends on the core crate, says "I mod Window", and returns its registration.
//! pub struct Star;
//! pub struct Starred(pub u32);
//! impl<C> Mod<Window, C> for Star {
//!     type Child = Starred;
//!     fn attach(&self, window: &mut Window, _cx: &C) -> Starred {
//!         window.title.push('*');
//!         Starred(1)
//!     }
//! }
//! pub fn register_star() -> Attach<Window, Star> { di::attach(Star) }
//!
//! // The app runs every crate's registration, in the order it chooses.
//! let registry = Registry::new().with(register_core()).with(register_star());
//! let mut window = open_window(&registry, "main");
//! assert_eq!(window.title, "main*");
//! window.child_mut::<Starred, _>().0 += 1;
//! let window: Window = window.into_parent(); // the children are dropped here
//! # drop(window);
//! ```
//!
//! # How it works
//!
//! - [`Registry<S>`] is a value. `S` is a list of slots, one per declared parent type, and each
//!   slot is the list of the mods registered for that parent ([`Slot`]). A
//!   registration ([`Parent`], [`Attach`], or a pair of them) is folded in with
//!   [`Registry::with`], which returns a registry of another type. Registering allocates nothing.
//! - [`Create::create`] finds the slot of `P` at compile time, lets every mod in it attach, in
//!   registration order, and returns [`Scope<P, K>`]. `K` is the nested pair of the mods'
//!   children, for example `(Attached<(Clock, ())>, (ResizeLog, ((), ())))`.
//! - `Scope` declares the children before the parent and has no `Drop` impl: the fields drop in
//!   declaration order, so the last attached child goes first and the parent last.
//!   [`Scope::into_parent`] is a plain destructuring.
//! - A mod that needs the registry (to create another parent, so that this one gets its own mods)
//!   bounds its context: `impl<C: Create<StatusBar, I>, I> Mod<Window, C, I> for ..`. Its child
//!   type then contains `Scope<StatusBar, C::Children>`: nested mods are nested types.
//! - Behaviour that mods change belongs to the crate that defines the parent. It declares a trait
//!   for the children (hooks with empty defaults), implements it for `()` and for pairs, and
//!   implements the behaviour for `Scope<Parent, K> where K: ThatTrait`. See `core::WindowMod`.
//!
//! # What differs from a runtime registry
//!
//! - **Registration is a value, not an effect.** A crate's registration function *returns* what it
//!   wants registered; it does not receive the registry. The app folds it in with `with`.
//! - **Parent types are declared.** Stable Rust cannot ask a type-level list for "every mod of
//!   `P`", nor default to "none" for an unknown `P` (both need negative reasoning or
//!   specialization). So the crate that defines `P` registers [`parent::<P>()`](parent), and mods
//!   are pushed into that slot when they register. A mod registered before its parent's
//!   declaration, or a `create` of an undeclared parent, does not compile.
//! - **Index parameters.** A slot is found by an inferred index type (`I` in [`Create<P, I>`] and
//!   [`Mod<P, C, I>`]). Code that is generic over the registry carries that parameter; callers
//!   never write it. Declaring a parent twice makes the index ambiguous (E0283).
//! - **Every type is part of the composition's type.** The registry and the scopes cannot be named
//!   without spelling the whole list; a registration cannot depend on run-time data except
//!   through `Option<M>`; a set of mods that is only known at run time is not a type, and can
//!   only be hosted as one mod that boxes (`sketches/tests/dynamic.rs`). A mod of `X` that
//!   creates an `X` is an infinite type and does not compile.
//! - **No `'static` bound anywhere**, since nothing is keyed by `TypeId`; and `Send`/`Sync` follow
//!   from the stored mods and children.
//!
//! # Commands
//!
//! Run from `research/attach-static`:
//!
//! - `cargo +stable run -p app`: the shared "editor" scenario and its checks c1 to c11.
//! - `cargo +stable run --release -p measure`: allocations, time and sizes against a hand-written
//!   struct.
//! - `cargo +stable run -p diagnostics` (also with `+nightly`): what the compiler says for each
//!   must-not-compile case in `fixtures/`, each paired with a control that compiles.
//! - `cargo +stable run --release -p scale`: compile time and code size with 4, 16 and 64 mods.
//! - `cargo +stable test`: the doc example above, the variant in `variants/declared` and the
//!   extension sketches in `sketches/`.
//! - `cargo +stable tree -p app -e normal`: the dependency graph behind check c1.

#![no_std]
#![forbid(unsafe_code)]

mod list;

use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};

pub use list::{Async, AsyncMods, Failed, Find, Here, Mods, Never, Plain, Push, Slot, SlotOf, There, Try, TryMods};

/// The registry: a value whose type lists every declared parent type with the mods registered for
/// it, and whose fields are those mods.
pub struct Registry<S = ()> {
    slots: S,
}

impl Registry {
    pub const fn new() -> Self {
        Registry { slots: () }
    }
}

impl Default for Registry {
    fn default() -> Self {
        Registry::new()
    }
}

impl<S> Registry<S> {
    /// Folds one registration into the registry. The result is a registry of another type.
    pub fn with<R, I>(self, registration: R) -> Registry<R::Out>
    where
        R: Register<S, I>,
    {
        Registry { slots: registration.register(self.slots) }
    }
}

/// Something a crate asks to have registered: [`Parent`], [`Attach`], `()`, or a pair of
/// registrations, which registers the first and then the second.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a registration",
    note = "a registration is `di::parent::<P>()`, `di::attach::<P, _>(a_mod)`, `()`, or a pair of registrations"
)]
pub trait Register<S, I> {
    /// The slot list after this registration.
    type Out;
    fn register(self, slots: S) -> Self::Out;
}

/// Registration that declares `P` as a parent type: the registry can create it, and mods can be
/// registered for it from then on.
pub struct Parent<P>(PhantomData<fn(P)>);

/// Declares `P` as a parent type. The crate that defines `P` registers this.
pub fn parent<P>() -> Parent<P> {
    Parent(PhantomData)
}

impl<P, S> Register<S, ()> for Parent<P> {
    type Out = (Slot<P, ()>, S);

    fn register(self, slots: S) -> Self::Out {
        (Slot::new(()), slots)
    }
}

/// Registration of `M` as a mod of the parent type `P`.
pub struct Attach<P, M> {
    the_mod: M,
    parent: PhantomData<fn(P)>,
}

/// Registers `the_mod` as a mod of `P`. `P` is usually inferred from the return type of the
/// crate's registration function.
pub fn attach<P, M>(the_mod: M) -> Attach<P, M> {
    Attach { the_mod, parent: PhantomData }
}

impl<P, M, S, I> Register<S, I> for Attach<P, M>
where
    S: Push<P, Plain<M>, I>, // JUDGE: was `Push<P, M, I>`
{
    type Out = S::Out;

    fn register(self, slots: S) -> Self::Out {
        slots.push(Plain(self.the_mod))
    }
}

// ---- JUDGE: fallible and async registrations, mods and creates -------------------------------

/// Registration of `M` as a fallible mod of `P`.
pub struct TryAttach<P, M> {
    the_mod: M,
    parent: PhantomData<fn(P)>,
}

pub fn try_attach<P, M>(the_mod: M) -> TryAttach<P, M> {
    TryAttach { the_mod, parent: PhantomData }
}

impl<P, M, S, I> Register<S, I> for TryAttach<P, M>
where
    S: Push<P, Try<M>, I>,
{
    type Out = S::Out;

    fn register(self, slots: S) -> Self::Out {
        slots.push(Try(self.the_mod))
    }
}

/// Registration of `M` as an async mod of `P`.
pub struct AttachAsync<P, M> {
    the_mod: M,
    parent: PhantomData<fn(P)>,
}

pub fn attach_async<P, M>(the_mod: M) -> AttachAsync<P, M> {
    AttachAsync { the_mod, parent: PhantomData }
}

impl<P, M, S, I> Register<S, I> for AttachAsync<P, M>
where
    S: Push<P, Async<M>, I>,
{
    type Out = S::Out;

    fn register(self, slots: S) -> Self::Out {
        slots.push(Async(self.the_mod))
    }
}

/// A mod whose constructor may fail, with its own error type.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is registered as a fallible mod of `{P}` but is not one in this registry",
    note = "a fallible mod implements `TryMod<Parent, C>`; if it creates another parent it needs `C: TryCreate<Other, I>`"
)]
pub trait TryMod<P, C, I = ()> {
    type Child;
    type Error;
    fn try_attach(&self, parent: &mut P, cx: &C) -> Result<Self::Child, Self::Error>;
}

/// A mod whose constructor is async.
pub trait AsyncMod<P, C, I = ()> {
    type Child;
    fn attach(&self, parent: &mut P, cx: &C) -> impl Future<Output = Self::Child>;
}

/// A registry that can create `P` when some of its mods may fail.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot create `{P}` with its mods, not even fallibly",
    note = "every mod of `{P}` has to be infallible or fallible; an async mod needs `AsyncCreate`"
)]
pub trait TryCreate<P, I> {
    type Children;
    type Error;
    /// On failure the children built so far are dropped, last attached first, then the parent.
    fn try_create(&self, parent: P) -> Result<Scope<P, Self::Children>, Self::Error>;
}

impl<P, S, L, IS, IL> TryCreate<P, (IS, IL)> for Registry<S>
where
    S: SlotOf<P, IS, Mods = L>,
    L: TryMods<P, Registry<S>, IL>,
{
    type Children = L::Children;
    type Error = L::Error;

    fn try_create(&self, mut parent: P) -> Result<Scope<P, L::Children>, L::Error> {
        let children = self.slots.mods().try_attach(&mut parent, self)?;
        Ok(Scope { children, parent })
    }
}

/// A registry that can create `P` when some of its mods are async.
pub trait AsyncCreate<P, I> {
    type Children;
    fn create_async(&self, parent: P) -> impl Future<Output = Scope<P, Self::Children>>;
}

impl<P, S, L, IS, IL> AsyncCreate<P, (IS, IL)> for Registry<S>
where
    S: SlotOf<P, IS, Mods = L>,
    L: AsyncMods<P, Registry<S>, IL>,
{
    type Children = L::Children;

    async fn create_async(&self, mut parent: P) -> Scope<P, L::Children> {
        let children = self.slots.mods().attach(&mut parent, self).await;
        Scope { children, parent }
    }
}

impl<S> Register<S, ()> for () {
    type Out = S;

    fn register(self, slots: S) -> S {
        slots
    }
}

impl<A, B, S, Mid, IA, IB> Register<S, (IA, IB)> for (A, B)
where
    A: Register<S, IA, Out = Mid>,
    B: Register<Mid, IB>,
{
    type Out = B::Out;

    fn register(self, slots: S) -> Self::Out {
        self.1.register(self.0.register(slots))
    }
}

/// A mod of the parent type `P`, usable in a registry of type `C`.
///
/// `C` is the whole registry. A mod that only looks at its parent is generic over every `C`. A mod
/// that creates another parent type `Q` through the registry requires `C: Create<Q, I>` and passes
/// that bound's index parameter on as its own `I`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is registered as a mod of `{P}` but is not one in this registry",
    label = "`{Self}` does not implement `Mod<{P}, _>` here",
    note = "a mod is registered for the parent type named in its `impl Mod<Parent, C> for ...`"
)]
pub trait Mod<P, C, I = ()> {
    /// The value that rides along with the parent; `()` for a mod that only patches.
    type Child;

    /// Called once per created parent, in registration order, before the parent is handed out.
    fn attach(&self, parent: &mut P, cx: &C) -> Self::Child;
}

/// A closure as a mod: it may patch the parent, and what it returns rides along.
///
/// A wrapper type and not an impl for every `F: Fn(&mut P) -> K`: with such a blanket impl the
/// compiler stops explaining why a hand-written `Mod` impl does not apply.
pub struct ModFn<F>(F);

/// Makes a mod from a closure, for `attach::<P, _>(mod_fn(|parent: &mut P| ..))`.
pub fn mod_fn<F>(f: F) -> ModFn<F> {
    ModFn(f)
}

impl<P, C, K, F> Mod<P, C> for ModFn<F>
where
    F: Fn(&mut P) -> K,
{
    type Child = K;

    fn attach(&self, parent: &mut P, _cx: &C) -> K {
        (self.0)(parent)
    }
}

/// A mod that is switched on or off when the registry is built; its child is an `Option`.
impl<P, C, I, M> Mod<P, C, I> for Option<M>
where
    M: Mod<P, C, I>,
{
    type Child = Option<M::Child>;

    fn attach(&self, parent: &mut P, cx: &C) -> Self::Child {
        self.as_ref().map(|the_mod| the_mod.attach(parent, cx))
    }
}

/// A registry that can create `P` with its mods.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot create `{P}` with its mods",
    note = "`di::Registry` implements `Create<P, _>` for every parent type `P` declared in it"
)]
pub trait Create<P, I> {
    /// The children the mods of `P` attach, last attached first.
    type Children;

    /// Lets every mod of `P` attach to `parent`, in registration order.
    ///
    /// If a mod panics, the children attached so far are dropped, last attached first, and then
    /// the parent.
    fn create(&self, parent: P) -> Scope<P, Self::Children>;
}

impl<P, S, L, IS, IL> Create<P, (IS, IL)> for Registry<S>
where
    S: SlotOf<P, IS, Mods = L>,
    L: Mods<P, Registry<S>, IL>,
{
    type Children = L::Children;

    fn create(&self, mut parent: P) -> Scope<P, L::Children> {
        let children = self.slots.mods().attach(&mut parent, self);
        Scope { children, parent }
    }
}

/// A parent together with the children its mods attached.
///
/// Dereferences to the parent. Dropping it drops the children, last attached first, and then the
/// parent.
pub struct Scope<P, K> {
    // Declared before `parent`: fields drop in declaration order.
    children: K,
    parent: P,
}

impl<P, K> Scope<P, K> {
    /// The parent and its children, for behaviour that involves both.
    pub fn parts(&self) -> (&P, &K) {
        (&self.parent, &self.children)
    }

    pub fn parts_mut(&mut self) -> (&mut P, &mut K) {
        (&mut self.parent, &mut self.children)
    }

    /// Drops the children, last attached first, and returns the parent.
    pub fn into_parent(self) -> P {
        let Scope { children, parent } = self;
        drop(children);
        parent
    }

    /// The child of type `T`. Ambiguous (E0283) if two mods attached a `T`.
    pub fn child<T, I>(&self) -> &T
    where
        K: Find<T, I>,
    {
        self.children.find()
    }

    pub fn child_mut<T, I>(&mut self) -> &mut T
    where
        K: Find<T, I>,
    {
        self.children.find_mut()
    }
}

impl<P, K> Deref for Scope<P, K> {
    type Target = P;

    fn deref(&self) -> &P {
        &self.parent
    }
}

impl<P, K> DerefMut for Scope<P, K> {
    fn deref_mut(&mut self) -> &mut P {
        &mut self.parent
    }
}
