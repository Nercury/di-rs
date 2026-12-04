// Mistake: a mod creates a parent type through the registry, and its registration forgets to
// declare that type.
use core::{OpenWindow, Window, WindowMod};
use di::{Attach, Create, Mod, Registry, Scope};

pub struct Panel;
pub struct AttachPanel;
pub struct Attached<K>(pub Scope<Panel, K>);

impl<C, I> Mod<Window, C, I> for AttachPanel
where
    C: Create<Panel, I>,
{
    type Child = Attached<C::Children>;
    fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
        Attached(cx.create(Panel))
    }
}
impl<K> WindowMod for Attached<K> {}

pub fn register() -> Attach<Window, AttachPanel> {
    di::attach(AttachPanel)
}

fn main() {
    let registry = Registry::new().with(core::register()).with(register());
    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}
