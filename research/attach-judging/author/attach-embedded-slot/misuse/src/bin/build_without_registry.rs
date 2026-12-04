// Mistake: making a parent without the registry.
use di::Slot;
use mod_statusbar::StatusBar;
fn main() {
    let slot: Slot = Slot::new();
    let _ = slot;
    let _bar: Option<StatusBar> = None;
}
