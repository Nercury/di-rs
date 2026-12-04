//! Must not compile: a parent that embeds a slot cannot derive Clone or Default, and cannot be
//! built without a registry.
use di::Slot;

#[derive(Clone, Default)]
pub struct Panel {
    mods: Slot,
    pub title: String,
}

fn main() {
    let _ = Panel { mods: Slot::new(), title: String::new() };
}
