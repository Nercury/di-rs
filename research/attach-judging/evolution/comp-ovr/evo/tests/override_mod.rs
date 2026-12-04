//! App override on attach-components: `detach` and `replace` added to its real di
//! (comp-ovr/di). The four scenario mod crates are UNCHANGED: a component's type is its key.
use di::{Registry, Scope};
use editor_core::{Theme, Window, WindowOps, open_window};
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

#[test]
fn o1_detach_a_component_mod_with_its_hooks() {
    let mut registry = Registry::new();
    register_all(&mut registry);
    assert_eq!(render(&registry), "main 1x2 dark resizes=1 status[clock]");

    // The logger held slot 0 and two hooks; the status bar's hook has to move from slot 1 to 0.
    assert!(registry.detach::<Window, Logger>());
    assert_eq!(render(&registry), "main 1x2 dark status[clock]");
    assert!(!registry.detach::<Window, Logger>());
}

#[test]
fn o2_replace_a_constructor_and_keep_the_mods_hooks() {
    let mut registry = Registry::new();
    register_all(&mut registry);
    // The app builds the logger its own way; mod-logger's hooks keep working on it.
    registry.replace::<Window, Logger>(|_, _| {
        let mut logger = Logger::new(None);
        logger.resizes = 100;
        logger
    });
    assert_eq!(render(&registry), "main 1x2 dark resizes=101 status[clock]");
}

#[test]
fn o3_what_has_no_key_and_what_is_stranded() {
    // mod-theme is a patch: it has no identity, so there is nothing to pass to `detach`.
    // The app can only undo it with a patch of its own, registered later.
    let mut registry = Registry::new();
    register_all(&mut registry);
    registry.patch(|_, window: &mut Window| window.theme = Theme::Light);
    assert_eq!(render(&registry), "main 1x2 light resizes=1 status[clock]");

    // Detaching the status bar strands mod-clock: its plan for StatusBar stays and never runs.
    let mut registry = Registry::new();
    register_all(&mut registry);
    assert!(registry.detach::<Window, Scope<StatusBar>>());
    assert_eq!(render(&registry), "main 1x2 dark resizes=1");
}
