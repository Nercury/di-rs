// Mistake: the closure does not say which parent type it mods.
use core::Theme;
fn main() {
    let mut builder = di::Builder::new();
    builder.attach(|_, window| window.theme = Theme::Dark);
    let _ = builder.build();
}
