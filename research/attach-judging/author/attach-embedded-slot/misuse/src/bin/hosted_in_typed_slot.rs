// A mod of Window wants its own value to be moddable without embedding a slot: `Hosted<Local>`.
use di::{Hosted, Registry};
use editor_core::{Window, WindowMod};

pub struct Minimap {
    pub zoom: u32,
}

impl WindowMod for Hosted<Minimap> {}

pub fn register(registry: &mut Registry) {
    registry.attach(|registry, _: &mut Window| registry.host(Minimap { zoom: 1 }));
}

fn main() {}
