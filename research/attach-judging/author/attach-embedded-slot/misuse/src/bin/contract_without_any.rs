// Mistake: the contract trait lacks the `Any` supertrait.
use di::{Host, Registry, Slot};

trait PanelMod {
    fn on_show(&mut self) {}
}
di::contract!(PanelMod);

struct Panel {
    mods: Slot<dyn PanelMod>,
}

impl Host for Panel {
    type Mod = dyn PanelMod;
    fn slot(&mut self) -> &mut Slot<dyn PanelMod> {
        &mut self.mods
    }
}

fn main() {
    let registry = Registry::new();
    let _panel = registry.build(|mods| Panel { mods });
}
