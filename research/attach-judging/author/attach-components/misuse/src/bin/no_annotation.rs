// Mistake: the closure does not say which parent type it mods.
use editor_core::Theme;
fn main() {
    let mut registry = di::Registry::new();
    registry.patch(|_, window| window.theme = Theme::Dark);
}
