// Mistake: the holder asks a window for a value that belongs to the status bar.
use di::Registry;
use mod_clock::Clock;
fn main() {
    let registry = Registry::new();
    let window = editor_core::open_window(&registry, "main");
    let _ = window.get_mod::<Clock>();
}
