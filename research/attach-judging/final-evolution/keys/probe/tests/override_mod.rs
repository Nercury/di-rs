//! The app disables or replaces one mod, on `di-keys` (a patched copy of the build under test).
//!
//! The scenario's logger, status bar and clock are the UNCHANGED crates: a mod with a child has
//! an identity already, `(parent type, child type)`. The theme mod is a pure patch and has none,
//! so the copy used here publishes a key (../keyed-mod-theme, +4 -1 lines).

use std::panic::{AssertUnwindSafe, catch_unwind};

use di::{Builder, Event, EventMut, Scope};
use editor_core::{Log, Render, Resized, Window, WindowOps, open_window};
use mod_statusbar::StatusBar;

fn register_all(builder: &mut Builder, log: &Log) {
    keyed_mod_theme::register(builder);
    mod_logger::register(builder, Some(log.clone()));
    mod_statusbar::register(builder, Some(log.clone()));
    mod_clock::register(builder, Some(log.clone()));
}

fn render(builder: Builder) -> String {
    let registry = builder.build();
    let cx = registry.cx();
    let mut window = open_window(cx, "main");
    window.resize(cx, 1, 2);
    window.render(cx)
}

fn panic_message(run: impl FnOnce()) -> String {
    let panic = catch_unwind(AssertUnwindSafe(run)).expect_err("a panic");
    panic
        .downcast_ref::<String>()
        .cloned()
        .or(panic.downcast_ref::<&str>().map(|text| text.to_string()))
        .unwrap_or_default()
}

/// O1. Disable one mod, before or after it registered: a pure patch by its key, a mod with a
/// child by the type of the child. The hooks of the disabled mod go with it, and the hooks of the
/// mods after it still find their children, which moved up one slot.
#[test]
fn o1_disable_one_mod_before_or_after_its_registration() {
    let log = Log::new();
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    builder.disable::<keyed_mod_theme::DarkTheme>();
    assert_eq!(render(builder), "main 1x2 light resizes=1 status[clock]");

    let mut builder = Builder::new();
    builder.disable_child::<Window, mod_logger::Logger>(); // before the registration ran
    register_all(&mut builder, &log);
    let registry = builder.build();
    let cx = registry.cx();
    let mut window = open_window(cx, "main");
    window.resize(cx, 1, 2);
    assert_eq!(window.render(cx), "main 1x2 dark status[clock]", "the status bar's hook found its child in slot 0");
    assert_eq!(window.child_count(), 1);
    assert!(window.child::<mod_logger::Logger>().is_none());

    // A mod of a mod: the clock, attached to the status bar.
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    builder.disable_child::<StatusBar, mod_clock::Clock>();
    assert_eq!(render(builder), "main 1x2 dark resizes=1 status[]");
}

/// The app's own logger, with a child of another type and hooks of its own.
struct Tally {
    renders: std::cell::Cell<u32>,
    resizes: u32,
}

/// A logger that publishes a key, as a mod crate would.
enum LoggerKey {}
struct KeyedLogger {
    resizes: u32,
}
fn register_keyed_logger(builder: &mut Builder) {
    builder
        .attach(|_, _: &mut Window| KeyedLogger { resizes: 0 })
        .key::<LoggerKey>()
        .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
        .on::<Render>(|_, _, logger, render| render.out.push_str(&format!(" resizes={}", logger.resizes)));
}

/// O2. Replace keeps the position in the order: the replacement's child sits where the replaced
/// child sat, and its hooks run where the replaced hooks ran, although they registered last.
#[test]
fn o2_replace_keeps_the_position_in_the_order() {
    let mut builder = Builder::new();
    keyed_mod_theme::register(&mut builder);
    register_keyed_logger(&mut builder);
    mod_statusbar::register(&mut builder, None);
    mod_clock::register(&mut builder, None);
    assert_eq!(render(builder), "main 1x2 dark resizes=1 status[clock]");

    let mut builder = Builder::new();
    keyed_mod_theme::register(&mut builder);
    register_keyed_logger(&mut builder);
    mod_statusbar::register(&mut builder, None);
    mod_clock::register(&mut builder, None);
    builder
        .replace::<LoggerKey, _, _, _>(|_, _: &mut Window| Tally { renders: std::cell::Cell::new(0), resizes: 0 })
        .on_mut::<Resized>(|_, _, tally, _| tally.resizes += 10)
        .on::<Render>(|_, _, tally, render| {
            tally.renders.set(tally.renders.get() + 1);
            render.out.push_str(&format!(" app-logger={}", tally.resizes));
        });
    let registry = builder.build();
    let cx = registry.cx();
    let mut window = open_window(cx, "main");
    window.resize(cx, 1, 2);
    // The app's part renders before the status bar's, which registered before the replacement.
    assert_eq!(window.render(cx), "main 1x2 dark app-logger=10 status[clock]");
    assert!(window.child::<KeyedLogger>().is_none());
    assert_eq!(window.child::<Tally>().map(|tally| tally.renders.get()), Some(1));
}

/// O3. Replacing a pure patch by a mod with a child, and a mod with a child by a pure patch: the
/// slots of every later child shift, and the hooks registered before the replacement follow.
#[test]
fn o3_a_replacement_may_change_whether_the_mod_keeps_a_child() {
    struct Palette(&'static str);

    let log = Log::new();
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    builder
        .replace::<keyed_mod_theme::DarkTheme, _, _, _>(|_, _: &mut Window| Palette("sepia"))
        .on::<Render>(|_, _, palette, render| render.out.push_str(&format!(" palette={}", palette.0)));
    let registry = builder.build();
    let cx = registry.cx();
    let mut window = open_window(cx, "main");
    window.resize(cx, 1, 2);
    assert_eq!(window.render(cx), "main 1x2 light palette=sepia resizes=1 status[clock]");
    assert_eq!(window.child_count(), 3, "the palette took slot 0; logger and status bar moved up");

    let mut builder = Builder::new();
    keyed_mod_theme::register(&mut builder);
    register_keyed_logger(&mut builder);
    mod_statusbar::register(&mut builder, None);
    mod_clock::register(&mut builder, None);
    builder.replace::<LoggerKey, _, _, _>(|_, window: &mut Window| window.title.push('!'));
    assert_eq!(render(builder), "main! 1x2 dark status[clock]");
}

/// O4. A hook without a child has no handle and so no key. It gets an identity as the hook of a
/// patch that does nothing, at the price of one indirect call per create.
#[test]
fn o4_a_hook_alone_is_keyed_through_an_empty_patch() {
    enum Banner {}
    let mut builder = Builder::new();
    builder.on::<Render>(|_, _, render| render.out.push_str(" [no key]"));
    builder
        .attach(|_, _: &mut Window| ())
        .key::<Banner>()
        .on::<Render>(|_, _, (), render| render.out.push_str(" [banner]"));
    builder.disable::<Banner>();
    assert_eq!(render(builder), "main 1x2 light [no key]");
}

/// O5. What di cannot see, and what it reports.
#[test]
fn o5_what_di_cannot_see() {
    let log = Log::new();

    // Disabling the status bar strands the clock: its registration stays, never runs, and
    // nothing says so.
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    builder.disable_child::<Window, Scope<StatusBar>>();
    assert_eq!(render(builder), "main 1x2 dark resizes=1");

    // The unchanged mod-theme published no key: the app has no name for its patch.
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    builder.disable::<keyed_mod_theme::DarkTheme>();
    let report = panic_message(|| drop(builder.build()));
    println!("O5 keys: {report}");
    assert_eq!(report, "di: disabled, but never registered: key `keyed_mod_theme::DarkTheme`");

    // A child type nothing attaches is reported the same way, with the wrong parent named.
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    builder.disable_child::<Window, mod_clock::Clock>();
    let report = panic_message(|| drop(builder.build()));
    assert_eq!(report, "di: disabled, but never registered: `mod_clock::Clock` attached to `editor_core::Window`");

    // Replacing with a child type another mod already attaches is rejected like a duplicate.
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    let report = panic_message(|| {
        builder.replace::<keyed_mod_theme::DarkTheme, _, _, _>(|_, _: &mut Window| mod_logger::Logger::new(None));
    });
    assert!(report.contains("`mod_logger::Logger` is already attached to `editor_core::Window`"), "{report}");

    // A key used for a mod of another parent type.
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    let report = panic_message(|| {
        builder.replace::<keyed_mod_theme::DarkTheme, _, _, _>(|_, _: &mut StatusBar| ());
    });
    assert_eq!(report, "di: the key `keyed_mod_theme::DarkTheme` is not a mod of `mod_statusbar::StatusBar`");
}

/// O6. Order across many mods, events and both hook kinds after a disable and a replace: every
/// hook that remains is lent its own child, and the hooks of an event run in the order of the
/// mods they belong to.
#[test]
fn o6_slots_stay_consistent_under_disable_and_replace() {
    struct Board {
        log: Vec<String>,
    }
    enum Tick {}
    impl EventMut for Tick {
        type Parent = Board;
        type Args<'a> = ();
    }
    enum Show {}
    impl Event for Show {
        type Parent = Board;
        type Args<'a> = Vec<String>;
    }
    struct Piece<const N: usize>(u32);
    enum Key<const N: usize> {}

    fn piece<const N: usize>(builder: &mut Builder) {
        builder
            .attach(|_, _: &mut Board| Piece::<N>(0))
            .key::<Key<N>>()
            .on_mut::<Tick>(|_, board, piece, ()| {
                piece.0 += 1;
                board.log.push(format!("tick {N}"));
            })
            .on::<Show>(|_, _, piece, shown| shown.push(format!("{N}:{}", piece.0)));
    }

    let mut builder = Builder::new();
    piece::<0>(&mut builder);
    builder.on::<Show>(|_, _, shown| shown.push("bare".to_string()));
    piece::<1>(&mut builder);
    builder.attach(|_, board: &mut Board| board.log.push("patched".to_string()));
    piece::<2>(&mut builder);
    piece::<3>(&mut builder);
    piece::<4>(&mut builder);
    builder.disable::<Key<1>>();
    builder
        .replace::<Key<3>, _, _, _>(|_, _: &mut Board| "three")
        .on::<Show>(|_, _, text, shown| shown.push(format!("replaced:{text}")));
    let registry = builder.build();
    let cx = registry.cx();
    let mut board = cx.create(Board { log: Vec::new() });
    board.emit_mut::<Tick>(cx, &mut ());
    board.emit_mut::<Tick>(cx, &mut ());
    let mut shown = Vec::new();
    board.emit::<Show>(cx, &mut shown);
    assert_eq!(shown, ["0:2", "bare", "2:2", "replaced:three", "4:2"]);
    assert_eq!(board.log, ["patched", "tick 0", "tick 2", "tick 4", "tick 0", "tick 2", "tick 4"]);
    assert_eq!(board.child_count(), 4);
}
