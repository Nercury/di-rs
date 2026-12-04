//! Rejected: the app opens a window without having run `core::register()`.
//! Control: with it.

fn main() {
    let registry = di::Registry::new();
    #[cfg(feature = "control")]
    let registry = registry.with(core::register());

    let window = core::open_window(&registry, "main");
    drop(window);
}
