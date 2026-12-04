//! App override on attach-static: type-level `without` and `replacing` added to its real di
//! (static-ovr/di). Mod crates are unchanged: a mod's type is its key, and it is nameable.
use core::{OpenWindow, Window, WindowMod};
use di::{Mod, Registry};
use mod_logger::Logger;
use mod_statusbar::AttachStatusBar;
use mod_theme::DarkTheme;

macro_rules! full {
    () => {
        Registry::new()
            .with(core::register())
            .with(mod_theme::register())
            .with(mod_logger::register(None))
            .with(mod_statusbar::register(None))
            .with(mod_clock::register(None))
    };
}

fn render(mut window: impl OpenWindow) -> String {
    window.resize(1, 2);
    window.render()
}

/// The app's replacement for the logger.
struct LoudLogger;
struct Loud(u32);
impl<C> Mod<Window, C> for LoudLogger {
    type Child = Loud;
    fn attach(&self, _window: &mut Window, _cx: &C) -> Loud {
        Loud(0)
    }
}
impl WindowMod for Loud {
    fn resized(&mut self, _window: &mut Window) {
        self.0 += 10;
    }
    fn render(&self, _window: &Window, out: &mut String) {
        out.push_str(&format!(" LOUD={}", self.0));
    }
}

#[test]
fn o1_remove_and_replace_by_mod_type_after_the_registrations() {
    let registry = full!();
    assert_eq!(render(core::open_window(&registry, "main")), "main 1x2 dark resizes=1 status[clock]");

    // The app did not have to take any crate's registration value apart.
    let (_theme, registry) = full!().without::<Window, DarkTheme, _>();
    assert_eq!(render(core::open_window(&registry, "main")), "main 1x2 light resizes=1 status[clock]");

    let registry = full!().replacing::<Window, Logger, _, _>(LoudLogger);
    // Same place in the order: before the status bar.
    assert_eq!(render(core::open_window(&registry, "main")), "main 1x2 dark LOUD=10 status[clock]");
    println!("O1 static: registry type after replacing = {}", std::any::type_name_of_val(&registry));
}

#[test]
fn o2_stranded_dependents() {
    // Without the status bar's mod of Window, the clock's registration stays and never runs.
    let (_bar, registry) = full!().without::<Window, AttachStatusBar, _>();
    assert_eq!(render(core::open_window(&registry, "main")), "main 1x2 dark resizes=1");
}
