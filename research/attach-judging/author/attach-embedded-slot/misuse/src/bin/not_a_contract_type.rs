// Mistake: the value a mod attaches to a window does not implement the window's contract.
use editor_core::Window;
struct Notes(Vec<String>);
fn main() {
    let mut registry = di::Registry::new();
    registry.attach(|_, _: &mut Window| Notes(Vec::new()));
}
