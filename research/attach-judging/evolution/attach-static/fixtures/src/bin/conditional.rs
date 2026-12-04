//! Rejected: a registration made in one branch of an `if`. The branches build registries of two
//! different types.
//! Control: the mod is registered unconditionally as an `Option`, decided at run time.

use core::OpenWindow;

fn main() {
    let dark = std::env::args().count() > 1;
    let registry = di::Registry::new().with(core::register());

    #[cfg(not(feature = "control"))]
    let registry = if dark { registry.with(mod_theme::register()) } else { registry };
    #[cfg(feature = "control")]
    let registry = registry.with(di::attach::<core::Window, _>(dark.then_some(mod_theme::DarkTheme)));

    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}
