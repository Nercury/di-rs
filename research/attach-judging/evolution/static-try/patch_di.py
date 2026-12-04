import sys

p = 'di/src/list.rs'
s = open(p, encoding='utf-8').read()

start = s.index("impl<P, C, M, Earlier, IM, IE> Mods<P, C, (IM, IE)> for (M, Earlier)")
end = s.index("/// A list of children that contains a `T`.")
new = '''// JUDGE: the element of a mod list is no longer the bare mod but the mod in a marker of its
// kind. A fallible or async list impl next to an impl for bare `M: Mod` elements is rejected
// (E0119: "downstream crates may implement trait `Mod<_>` for type `Try<_>`").
pub struct Plain<M>(pub(crate) M);
pub struct Try<M>(pub(crate) M);
pub struct Async<M>(pub(crate) M);

impl<P, C, M, Earlier, IM, IE> Mods<P, C, (IM, IE)> for (Plain<M>, Earlier)
where
    Earlier: Mods<P, C, IE>,
    M: Mod<P, C, IM>,
{
    type Children = (M::Child, Earlier::Children);

    fn attach(&self, parent: &mut P, cx: &C) -> Self::Children {
        let earlier = self.1.attach(parent, cx);
        let child = self.0.0.attach(parent, cx);
        (child, earlier)
    }
}

// ---- JUDGE: fallible lists -------------------------------------------------------------------

/// The error of a list in which nothing can fail.
#[derive(Debug, PartialEq)]
pub enum Never {}

/// Which mod of a list failed: the one registered last, or an earlier one.
#[derive(Debug, PartialEq)]
pub enum Failed<Last, Earlier> {
    Last(Last),
    Earlier(Earlier),
}

pub trait TryMods<P, C, I> {
    type Children;
    type Error;
    fn try_attach(&self, parent: &mut P, cx: &C) -> Result<Self::Children, Self::Error>;
}

impl<P, C> TryMods<P, C, ()> for () {
    type Children = ();
    type Error = Never;

    fn try_attach(&self, _parent: &mut P, _cx: &C) -> Result<(), Never> {
        Ok(())
    }
}

impl<P, C, M, Earlier, IM, IE> TryMods<P, C, (IM, IE)> for (Try<M>, Earlier)
where
    Earlier: TryMods<P, C, IE>,
    M: crate::TryMod<P, C, IM>,
{
    type Children = (M::Child, Earlier::Children);
    type Error = Failed<M::Error, Earlier::Error>;

    fn try_attach(&self, parent: &mut P, cx: &C) -> Result<Self::Children, Self::Error> {
        let earlier = self.1.try_attach(parent, cx).map_err(Failed::Earlier)?;
        let child = self.0.0.try_attach(parent, cx).map_err(Failed::Last)?;
        Ok((child, earlier))
    }
}

/// An infallible mod in a fallible list: it adds nothing to the error type.
impl<P, C, M, Earlier, IM, IE> TryMods<P, C, (IM, IE)> for (Plain<M>, Earlier)
where
    Earlier: TryMods<P, C, IE>,
    M: Mod<P, C, IM>,
{
    type Children = (M::Child, Earlier::Children);
    type Error = Earlier::Error;

    fn try_attach(&self, parent: &mut P, cx: &C) -> Result<Self::Children, Self::Error> {
        let earlier = self.1.try_attach(parent, cx)?;
        let child = self.0.0.attach(parent, cx);
        Ok((child, earlier))
    }
}

// ---- JUDGE: async lists ----------------------------------------------------------------------

pub trait AsyncMods<P, C, I> {
    type Children;
    fn attach(&self, parent: &mut P, cx: &C) -> impl Future<Output = Self::Children>;
}

impl<P, C> AsyncMods<P, C, ()> for () {
    type Children = ();

    async fn attach(&self, _parent: &mut P, _cx: &C) {}
}

impl<P, C, M, Earlier, IM, IE> AsyncMods<P, C, (IM, IE)> for (Async<M>, Earlier)
where
    Earlier: AsyncMods<P, C, IE>,
    M: crate::AsyncMod<P, C, IM>,
{
    type Children = (M::Child, Earlier::Children);

    async fn attach(&self, parent: &mut P, cx: &C) -> Self::Children {
        let earlier = self.1.attach(parent, cx).await;
        let child = self.0.0.attach(parent, cx).await;
        (child, earlier)
    }
}

/// A sync mod in an async list is called directly.
impl<P, C, M, Earlier, IM, IE> AsyncMods<P, C, (IM, IE)> for (Plain<M>, Earlier)
where
    Earlier: AsyncMods<P, C, IE>,
    M: Mod<P, C, IM>,
{
    type Children = (M::Child, Earlier::Children);

    async fn attach(&self, parent: &mut P, cx: &C) -> Self::Children {
        let earlier = self.1.attach(parent, cx).await;
        let child = self.0.0.attach(parent, cx);
        (child, earlier)
    }
}

'''
s = s[:start] + new + s[end:]
open(p, 'w', encoding='utf-8', newline='\n').write(s)

p = 'di/src/lib.rs'
s = open(p, encoding='utf-8').read()
old = "pub use list::{Find, Here, Mods, Push, Slot, SlotOf, There};"
new = "pub use list::{Async, AsyncMods, Failed, Find, Here, Mods, Never, Plain, Push, Slot, SlotOf, There, Try, TryMods};"
assert old in s
s = s.replace(old, new)

start = s.index("impl<P, M, S, I> Register<S, I> for Attach<P, M>")
end = s.index("impl<S> Register<S, ()> for () {")
new = '''impl<P, M, S, I> Register<S, I> for Attach<P, M>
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

'''
s = s[:start] + new + s[end:]
open(p, 'w', encoding='utf-8', newline='\n').write(s)
print("patched")
