//! Rejected: a mod of `Window` attaches a child that does not implement `core::WindowMod`.
//! Control: the child implements it.

use core::Window;
use di::Mod;

struct Probe;
struct ProbeChild;

impl<C> Mod<Window, C> for Probe {
    type Child = ProbeChild;

    fn attach(&self, _window: &mut Window, _cx: &C) -> ProbeChild {
        ProbeChild
    }
}

#[cfg(feature = "control")]
impl core::WindowMod for ProbeChild {}

fn main() {
    let registry =
        di::Registry::new().with(core::register()).with(mod_theme::register()).with(di::attach::<Window, _>(Probe));
    let window = core::open_window(&registry, "main");
    drop(window);
}
