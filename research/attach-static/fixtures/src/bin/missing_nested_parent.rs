//! Rejected: a mod of `Window` creates a `Gadget` through the registry, and nothing declares
//! `Gadget` as a parent type.
//! Control: `Gadget` is declared before the mod is registered.

use core::{Window, WindowMod};
use di::{Create, Mod, Scope};

struct Gadget;

struct AttachGadget;
struct Carried<K>(#[allow(dead_code)] Scope<Gadget, K>);

impl<C, I> Mod<Window, C, I> for AttachGadget
where
    C: Create<Gadget, I>,
{
    type Child = Carried<C::Children>;

    fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
        Carried(cx.create(Gadget))
    }
}

impl<K> WindowMod for Carried<K> {}

fn main() {
    let registry = di::Registry::new().with(core::register());
    #[cfg(feature = "control")]
    let registry = registry.with(di::parent::<Gadget>());
    let registry = registry.with(di::attach::<Window, _>(AttachGadget));

    let window = core::open_window(&registry, "main");
    drop(window);
}
