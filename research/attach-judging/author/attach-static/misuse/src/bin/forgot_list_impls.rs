// Mistake: a parent's crate declares a hook trait for its children and forgets to forward it
// through `()` and pairs.
use core::{OpenWindow, Window, WindowMod};
use di::{Attach, Create, Mod, Parent, Registry, Scope};

pub struct Panel;
pub trait PanelMod {
    fn shown(&self) {}
}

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
impl<K: PanelMod> WindowMod for Attached<K> {
    fn render(&self, _window: &Window, _out: &mut String) {
        self.0.parts().1.shown();
    }
}

pub fn register() -> (Parent<Panel>, Attach<Window, AttachPanel>) {
    (di::parent(), di::attach(AttachPanel))
}

fn main() {
    let registry = Registry::new().with(core::register()).with(register());
    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}
