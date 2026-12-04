//! Rejected: the clock is registered before the crate that declares its parent, `StatusBar`.
//! Control: the same registrations in dependency order.

fn main() {
    let registry = di::Registry::new().with(core::register());

    #[cfg(not(feature = "control"))]
    let registry = registry.with(mod_clock::register(None)).with(mod_statusbar::register(None));
    #[cfg(feature = "control")]
    let registry = registry.with(mod_statusbar::register(None)).with(mod_clock::register(None));

    let window = core::open_window(&registry, "main");
    drop(window);
}
