//! Rejected: the registry is returned from a function as `impl Sized`, the only way to avoid
//! spelling its type. The opaque type hides the slot list, so nothing can be created from it.
//! Control: the return type is spelled out.

use di::Registry;

#[cfg(not(feature = "control"))]
fn build() -> impl Sized {
    Registry::new().with(core::register()).with(mod_theme::register())
}

#[cfg(feature = "control")]
fn build() -> Registry<(di::Slot<core::Window, (mod_theme::DarkTheme, ())>, ())> {
    Registry::new().with(core::register()).with(mod_theme::register())
}

fn main() {
    let registry = build();
    let window = core::open_window(&registry, "main");
    drop(window);
}
