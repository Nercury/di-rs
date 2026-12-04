//! An app disabling or replacing one mod, with `di` as it is: a registration is a value, and a
//! crate that registers several things returns a pair, so the app can take it apart, leave a part
//! out and register something else at the same place in the order.
//!
//! Left open: this works only while the crate's registration type is a transparent pair. A crate
//! that wants to keep that type private would need a named way to address its parts, and removing
//! a mod from an already built registry would need type-level removal by index in `di`.

use core::{OpenWindow, Window};
use di::{Create, Mod, Registry};
use mod_statusbar::{Attached, StatusBar};

/// The app's replacement for `mod_statusbar::AttachStatusBar`: a status bar with a first segment.
struct CompactStatusBar;

impl<C, I> Mod<Window, C, I> for CompactStatusBar
where
    C: Create<StatusBar, I>,
{
    type Child = Attached<C::Children>;

    fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
        let mut bar = cx.create(StatusBar::new(None));
        bar.segments.insert(0, "compact".to_string());
        Attached(bar)
    }
}

#[test]
fn the_app_replaces_one_mod_of_a_registration() {
    // `mod_statusbar::register` returns (the declaration of `StatusBar`, its mod of `Window`).
    let (declare_status_bar, _replaced) = mod_statusbar::register(None);

    let registry = Registry::new()
        .with(core::register())
        .with(declare_status_bar)
        .with(di::attach::<Window, _>(CompactStatusBar))
        .with(mod_clock::register(None));

    let window = core::open_window(&registry, "main");
    assert_eq!(window.render(), "main 800x600 light status[compact,clock]");
}

#[test]
fn the_app_drops_one_mod_of_a_registration() {
    let (declare_status_bar, _dropped) = mod_statusbar::register(None);

    // `StatusBar` stays a parent type, so the clock's registration still compiles; no window gets
    // a status bar.
    let registry = Registry::new().with(core::register()).with(declare_status_bar).with(mod_clock::register(None));

    let window = core::open_window(&registry, "main");
    assert_eq!(window.render(), "main 800x600 light");
}
