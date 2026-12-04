// Mistake (nobody's): a mod wants a foreign type to ride along with a window.
use editor_core::Window;
fn main() {
    let mut registry = di::Registry::new();
    registry.attach(|_, window: &mut Window| window.title.clone());
}
