// Third attempt: the child is the nested scope itself, and the mod crate implements core's
// hook trait for it.
use core::{Window, WindowMod};
use di::{Create, Mod, Scope};

pub struct Panel;
pub struct AttachPanel;

impl<C, I> Mod<Window, C, I> for AttachPanel
where
    C: Create<Panel, I>,
{
    type Child = Scope<Panel, C::Children>;
    fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
        cx.create(Panel)
    }
}

impl<K> WindowMod for Scope<Panel, K> {}
fn main() {}
