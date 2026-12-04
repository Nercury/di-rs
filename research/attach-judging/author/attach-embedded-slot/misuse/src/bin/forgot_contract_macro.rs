// Mistake: a parent declares a contract trait and forgets `di::contract!`.
use std::any::Any;
use di::{Host, Registry, Slot};

trait PanelMod: Any {
    fn on_show(&mut self) {}
}

struct Panel {
    mods: Slot<dyn PanelMod>,
}

impl Host for Panel {
    type Mod = dyn PanelMod;
    fn slot(&mut self) -> &mut Slot<dyn PanelMod> {
        &mut self.mods
    }
}

struct Badge;
impl PanelMod for Badge {}

fn main() {
    let mut registry = Registry::new();
    registry.attach(|_, _: &mut Panel| Badge);
    let panel = registry.build(|mods| Panel { mods });
    let _ = panel.mods.get::<Badge>();
}
