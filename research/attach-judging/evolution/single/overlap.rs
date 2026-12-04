// Can the step-1 list (bare mods as elements) get a fallible list impl next to it?
pub trait Mod<P> {}
pub trait TryMod<P> {}
pub struct Try<M>(pub M);
pub trait TryMods<P> {}
impl<P> TryMods<P> for () {}
impl<P, M: Mod<P>, E: TryMods<P>> TryMods<P> for (M, E) {}
impl<P, M: TryMod<P>, E: TryMods<P>> TryMods<P> for (Try<M>, E) {}
