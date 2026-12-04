//! Must not compile: sharing the scenario's registry between threads. Each mod value holds an
//! `Option<Rc<..>>` (the optional sink), so the registry, a struct of its mods, is not `Sync`.
//! With `--features control` only the theme mod is registered.
fn assert_sync<T: Sync>(_: &T) {}

fn main() {
    #[cfg(not(feature = "control"))]
    let registry = di::Registry::new()
        .with(core::register())
        .with(mod_theme::register())
        .with(mod_logger::register(None))
        .with(mod_statusbar::register(None))
        .with(mod_clock::register(None));
    #[cfg(feature = "control")]
    let registry = di::Registry::new().with(core::register()).with(mod_theme::register());
    assert_sync(&registry);
}
