// Mistake: a closure mod without a parameter type.
use core::{Theme, Window};
use di::Registry;

fn main() {
    let registry = Registry::new()
        .with(core::register())
        .with(di::attach::<Window, _>(di::mod_fn(|window| window.theme = Theme::Dark)));
    let _ = registry;
}
