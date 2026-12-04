// Mistake: a mod crate tries to emit core's event itself.
use editor_core::{Log, Render, open_window};
fn main() {
    let _log = Log::default();
    let registry = di::Registry::new();
    let mut window = open_window(&registry, "main");
    window.emit(&mut Render { out: String::new() });
}
