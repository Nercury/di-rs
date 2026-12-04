//! Must not compile: removing a mod type that was registered twice (the static design accepts
//! the double registration). Which one is meant?
use core::Window;
use mod_theme::DarkTheme;

fn main() {
    let registry = di::Registry::new().with(core::register()).with(mod_theme::register()).with(mod_theme::register());
    let (_theme, _registry) = registry.without::<Window, DarkTheme, _>();
}
