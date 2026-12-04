//! Must not compile: the builder's join sketch on the scenario's own Window, whose slot is typed
//! (`Slot<dyn WindowMod>`). With `--cfg control` the same join is made on the status bar, whose
//! slot is erased.
use di::Registry;
use editor_core::Window;
use mod_statusbar::StatusBar;

struct Tab(&'static str);

fn main() {
    let mut registry = Registry::new();
    #[cfg(not(control))]
    sketches::join::join(
        &mut registry,
        |window: &mut Window| window.title.clone(),
        |tab: &mut di::Hosted<Tab>| tab.0,
        |window, tab| format!("{window}/{tab}"),
    );
    #[cfg(control)]
    sketches::join::join(
        &mut registry,
        |bar: &mut StatusBar| bar.segments.len(),
        |tab: &mut di::Hosted<Tab>| tab.0,
        |bar, tab| format!("{bar}/{tab}"),
    );
    let _ = (registry, std::any::type_name::<Window>(), std::any::type_name::<StatusBar>());
}
