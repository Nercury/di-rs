//! Must not compile: another crate registers a FALLIBLE mod of StatusBar, while mod-statusbar,
//! unchanged, creates its StatusBar with the infallible `cx.create`.
use core::Window;
use di::{Registry, TryCreate, TryMod};
use mod_statusbar::StatusBar;

struct FallibleClock;
impl<C> TryMod<StatusBar, C> for FallibleClock {
    type Child = ();
    type Error = &'static str;
    fn try_attach(&self, _bar: &mut StatusBar, _cx: &C) -> Result<(), &'static str> {
        Err("no time source")
    }
}

fn main() {
    let registry = Registry::new()
        .with(core::register())
        .with(mod_statusbar::register(None))
        .with(di::try_attach::<StatusBar, _>(FallibleClock));
    // Neither the infallible nor the fallible create of a Window exists for this registry.
    #[cfg(not(feature = "second"))]
    let _ = core::open_window(&registry, "main");
    #[cfg(feature = "second")]
    let _ = registry.try_create(Window::new("main"));
    let _ = std::any::type_name::<Window>();
}
