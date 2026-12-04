// Second attempt: the index parameter is declared but not passed on to `Mod`.
use core::Window;
use di::{Create, Mod, Scope};

pub struct Panel;
pub struct AttachPanel;

impl<C, I> Mod<Window, C> for AttachPanel
where
    C: Create<Panel, I>,
{
    type Child = Scope<Panel, C::Children>;
    fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
        cx.create(Panel)
    }
}
fn main() {}
