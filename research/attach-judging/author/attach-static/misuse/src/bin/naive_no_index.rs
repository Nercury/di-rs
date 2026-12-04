// First attempt of a mod that creates a parent: no index parameter.
use core::Window;
use di::{Create, Mod, Scope};

pub struct Panel;
pub struct AttachPanel;

impl<C: Create<Panel>> Mod<Window, C> for AttachPanel {
    type Child = Scope<Panel, C::Children>;
    fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
        cx.create(Panel)
    }
}
fn main() {}
