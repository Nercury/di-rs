//! App override on attach-lean-erased with keys added to its real di (lean-ovr/di, +96 lines)
//! and each scenario mod registering under a public key type.
use std::panic::{AssertUnwindSafe, catch_unwind};

use core::{Log, Window};
use di::Builder;

fn register_all(builder: &mut Builder, log: &Log) {
    mod_theme::register(builder);
    mod_logger::register(builder, Some(log.clone()));
    mod_statusbar::register(builder, Some(log.clone()));
    mod_clock::register(builder, Some(log.clone()));
}

fn render(builder: Builder) -> String {
    let registry = builder.build();
    let mut window = core::open_window(registry.cx(), "main");
    window.resize(1, 2);
    window.render()
}

#[test]
fn o1_disable_one_mod_before_or_after_its_registration() {
    let log = Log::new();
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    builder.disable(mod_theme::DarkTheme);
    assert_eq!(render(builder), "main 1x2 light resizes=1 status[clock]");

    let mut builder = Builder::new();
    builder.disable(mod_logger::LoggerMod); // before the registration ran
    register_all(&mut builder, &log);
    assert_eq!(render(builder), "main 1x2 dark status[clock]");
}

#[test]
fn o2_replace_keeps_the_position_in_the_order() {
    let log = Log::new();
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    // The app's own logger takes the place of mod-logger's: its part still renders before the
    // status bar's, which was registered after it.
    builder.replace(mod_logger::LoggerMod, |_, window: &mut Window| {
        window.on_render(|out| out.push_str("app-logger"));
    });
    assert_eq!(render(builder), "main 1x2 dark app-logger status[clock]");
}

#[test]
fn o3_what_di_cannot_see() {
    let log = Log::new();

    // Disabling the status bar strands the clock: its registration stays, never runs, and
    // nothing says so.
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    builder.disable(mod_statusbar::StatusBarMod);
    assert_eq!(render(builder), "main 1x2 dark resizes=1");

    // Code that looks a replaced mod's child up by type gets None.
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    builder.replace(mod_logger::LoggerMod, |_, _: &mut Window| 7u8);
    let registry = builder.build();
    let window = core::open_window(registry.cx(), "main");
    assert!(window.child::<mod_logger::Logger>().is_none());
    assert_eq!(window.child::<u8>(), Some(&7));

    // A key nothing registered is reported when the registry is built.
    let mut builder = Builder::new();
    struct Typo;
    builder.disable(Typo);
    let report = catch_unwind(AssertUnwindSafe(|| builder.build())).err();
    let report = report.and_then(|panic| panic.downcast_ref::<String>().cloned());
    println!("O3 lean: {report:?}");
    assert!(report.is_some());
}
