// A mod of Window that opens a second window (a palette) for the window titled "main" only.
use core::{OpenWindow, Window, WindowMod};
use di::{Attach, Create, Mod, Registry, Scope};

pub struct AttachPalette;
pub struct Palette<K>(pub Option<Scope<Window, K>>);

impl<C, I> Mod<Window, C, I> for AttachPalette
where
    C: Create<Window, I>,
{
    type Child = Palette<C::Children>;
    fn attach(&self, window: &mut Window, cx: &C) -> Self::Child {
        Palette((window.title == "main").then(|| cx.create(Window::new("palette"))))
    }
}
impl<K> WindowMod for Palette<K> {}

fn register() -> Attach<Window, AttachPalette> {
    di::attach(AttachPalette)
}

fn main() {
    let registry = Registry::new().with(core::register()).with(register());
    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}
