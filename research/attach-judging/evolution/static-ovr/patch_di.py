p = 'di/src/list.rs'
s = open(p, encoding='utf-8').read()
s += '''
// ---- JUDGE: type-level removal and replacement of one mod, addressed by its type -------------

/// A mod list that contains an `M`: takes it out.
#[diagnostic::on_unimplemented(
    message = "no mod of type `{M}` is registered here",
    label = "`{M}` is not in `{Self}`"
)]
pub trait Pluck<M, I> {
    type Out;
    fn pluck(self) -> (M, Self::Out);
}

impl<M, Rest> Pluck<M, Here> for (M, Rest) {
    type Out = Rest;

    fn pluck(self) -> (M, Rest) {
        (self.0, self.1)
    }
}

#[diagnostic::do_not_recommend]
impl<M, Head, Rest, I> Pluck<M, There<I>> for (Head, Rest)
where
    Rest: Pluck<M, I>,
{
    type Out = (Head, Rest::Out);

    fn pluck(self) -> (M, Self::Out) {
        let (found, rest) = self.1.pluck();
        (found, (self.0, rest))
    }
}

/// A mod list that contains an `M`: puts an `N` in its place.
pub trait Swap<M, N, I> {
    type Out;
    fn swap(self, new: N) -> (M, Self::Out);
}

impl<M, N, Rest> Swap<M, N, Here> for (M, Rest) {
    type Out = (N, Rest);

    fn swap(self, new: N) -> (M, (N, Rest)) {
        (self.0, (new, self.1))
    }
}

#[diagnostic::do_not_recommend]
impl<M, N, Head, Rest, I> Swap<M, N, There<I>> for (Head, Rest)
where
    Rest: Swap<M, N, I>,
{
    type Out = (Head, Rest::Out);

    fn swap(self, new: N) -> (M, Self::Out) {
        let (found, rest) = self.1.swap(new);
        (found, (self.0, rest))
    }
}

/// A slot list with a slot for `P` that holds an `M`: removes that mod.
#[diagnostic::on_unimplemented(message = "`{M}` is not registered as a mod of `{P}` in this registry")]
pub trait Remove<P, M, I> {
    type Out;
    fn remove(self) -> (M, Self::Out);
}

impl<P, M, L, Rest, I> Remove<P, M, (Here, I)> for (Slot<P, L>, Rest)
where
    L: Pluck<M, I>,
{
    type Out = (Slot<P, L::Out>, Rest);

    fn remove(self) -> (M, Self::Out) {
        let (found, mods) = self.0.mods.pluck();
        (found, (Slot::new(mods), self.1))
    }
}

#[diagnostic::do_not_recommend]
impl<P, M, Head, Rest, IS, I> Remove<P, M, (There<IS>, I)> for (Head, Rest)
where
    Rest: Remove<P, M, (IS, I)>,
{
    type Out = (Head, Rest::Out);

    fn remove(self) -> (M, Self::Out) {
        let (found, rest) = self.1.remove();
        (found, (self.0, rest))
    }
}

/// A slot list with a slot for `P` that holds an `M`: replaces that mod by an `N`.
#[diagnostic::on_unimplemented(message = "`{M}` is not registered as a mod of `{P}` in this registry")]
pub trait Replace<P, M, N, I> {
    type Out;
    fn replace(self, new: N) -> (M, Self::Out);
}

impl<P, M, N, L, Rest, I> Replace<P, M, N, (Here, I)> for (Slot<P, L>, Rest)
where
    L: Swap<M, N, I>,
{
    type Out = (Slot<P, L::Out>, Rest);

    fn replace(self, new: N) -> (M, Self::Out) {
        let (found, mods) = self.0.mods.swap(new);
        (found, (Slot::new(mods), self.1))
    }
}

#[diagnostic::do_not_recommend]
impl<P, M, N, Head, Rest, IS, I> Replace<P, M, N, (There<IS>, I)> for (Head, Rest)
where
    Rest: Replace<P, M, N, (IS, I)>,
{
    type Out = (Head, Rest::Out);

    fn replace(self, new: N) -> (M, Self::Out) {
        let (found, rest) = self.1.replace(new);
        (found, (self.0, rest))
    }
}
'''
open(p, 'w', encoding='utf-8', newline='\n').write(s)

p = 'di/src/lib.rs'
s = open(p, encoding='utf-8').read()
old = "pub use list::{Find, Here, Mods, Push, Slot, SlotOf, There};"
assert old in s
s = s.replace(old, "pub use list::{Find, Here, Mods, Pluck, Push, Remove, Replace, Slot, SlotOf, Swap, There};")
old = '''/// Something a crate asks to have registered'''
assert old in s
s = s.replace(old, '''impl<S> Registry<S> {
    /// JUDGE: the registry without the mod `M` of `P`; also returns the mod.
    pub fn without<P, M, I>(self) -> (M, Registry<S::Out>)
    where
        S: Remove<P, M, I>,
    {
        let (found, slots) = self.slots.remove();
        (found, Registry { slots })
    }

    /// JUDGE: the registry with `new` in the place of the mod `M` of `P`.
    pub fn replacing<P, M, N, I>(self, new: N) -> Registry<S::Out>
    where
        S: Replace<P, M, N, I>,
    {
        Registry { slots: self.slots.replace(new).1 }
    }
}

/// Something a crate asks to have registered''', 1)
open(p, 'w', encoding='utf-8', newline='\n').write(s)
print('patched')
