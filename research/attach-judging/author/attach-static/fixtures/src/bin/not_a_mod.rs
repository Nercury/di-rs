//! Rejected: a mod of `StatusBar` is registered as a mod of `Window`. The registration itself
//! compiles; the error appears where a `Window` is created.
//! Control: the mod is registered for the parent type it implements `Mod` for.

use core::Window;
use mod_statusbar::StatusBar;

#[cfg(not(feature = "control"))]
type Registered = Window;
#[cfg(feature = "control")]
type Registered = StatusBar;

/// A mod of `StatusBar`.
struct Tick;

impl<C> di::Mod<StatusBar, C> for Tick {
    type Child = ();

    fn attach(&self, bar: &mut StatusBar, _cx: &C) {
        bar.segments.push("tick".to_string());
    }
}

fn main() {
    let registry = di::Registry::new()
        .with(core::register())
        .with(mod_statusbar::register(None))
        .with(di::attach::<Registered, _>(Tick));
    let window: di::Scope<Window, _> = core::open_window(&registry, "main");
    drop(window);
}
