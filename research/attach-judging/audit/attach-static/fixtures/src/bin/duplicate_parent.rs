//! Rejected: `core::register()` runs twice, so `Window` is declared twice.
//! Control: once.

fn main() {
    let registry = di::Registry::new().with(core::register());
    #[cfg(not(feature = "control"))]
    let registry = registry.with(core::register());

    let registry = registry.with(mod_theme::register());
    let window = core::open_window(&registry, "main");
    drop(window);
}
