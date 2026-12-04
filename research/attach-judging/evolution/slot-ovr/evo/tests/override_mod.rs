//! App override on attach-embedded-slot: `remove` and `replace` added to its real di
//! (slot-ovr/di), keyed by the type of the value a mod seats. Mod crates are unchanged.
use std::fmt::Write as _;

use di::Registry;
use editor_core::{Theme, Window, WindowBody, WindowMod, open_window};
use mod_logger::Logger;
use mod_statusbar::StatusBar;

fn register_all(registry: &mut Registry) {
    mod_theme::register(registry);
    mod_logger::register(registry, None);
    mod_statusbar::register(registry, None);
    mod_clock::register(registry, None);
}

fn render(registry: &Registry) -> String {
    let mut window = open_window(registry, "main");
    window.resize(1, 2);
    window.render()
}

/// The app's own logger: a different type, admitted because it implements the window's contract.
struct LoudLogger(u32);
impl WindowMod for LoudLogger {
    fn on_resize(&mut self, _window: &mut WindowBody<'_>, _from: (u32, u32)) {
        self.0 += 10;
    }
    fn render(&self, _window: &Window, out: &mut String) {
        let _ = write!(out, " LOUD={}", self.0);
    }
}

#[test]
fn o1_remove_and_replace_by_value_type() {
    let mut registry = Registry::new();
    register_all(&mut registry);
    assert_eq!(render(&registry), "[main] 1x2 dark resizes=1 status[clock]");

    assert_eq!(registry.remove::<Window, Logger>(), 1);
    assert_eq!(render(&registry), "[main] 1x2 dark status[clock]");

    let mut registry = Registry::new();
    register_all(&mut registry);
    registry.replace::<Window, _, Logger, _>(|_, _| LoudLogger(0));
    // Same place in the order: before the status bar.
    assert_eq!(render(&registry), "[main] 1x2 dark LOUD=10 status[clock]");
}

#[test]
fn o2_what_has_no_key_and_what_is_stranded() {
    // A patch seats nothing: every patch of Window has the "value type" `()`, so the theme patch
    // cannot be told apart from other patches. Removing by `()` removes them all.
    let mut registry = Registry::new();
    register_all(&mut registry);
    registry.patch(|_, window: &mut Window| window.title.push('!'));
    assert_eq!(registry.remove::<Window, ()>(), 2, "the theme patch and the app's own patch go together");
    assert_eq!(render(&registry), "[main] 1x2 light resizes=1 status[clock]");

    // Removing the status bar strands the clock silently.
    let mut registry = Registry::new();
    register_all(&mut registry);
    assert_eq!(registry.remove::<Window, StatusBar>(), 1);
    assert_eq!(render(&registry), "[main] 1x2 dark resizes=1");

    // No phases: a removal after a window exists leaves that window as it was built.
    let mut registry = Registry::new();
    register_all(&mut registry);
    let mut early = open_window(&registry, "early");
    registry.remove::<Window, Logger>();
    early.resize(3, 4);
    assert_eq!(early.render(), "[early] 3x4 dark resizes=1 status[clock]");
    let _ = Theme::Light;
}
