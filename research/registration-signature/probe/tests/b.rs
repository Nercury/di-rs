//! B: H1 plus identity for registration functions (`include`, `include_with`, `require`,
//! `disable`), with the scenario's crates of stage s4.

mod common;

use b_core::{Log, WindowOps, open_window_async, try_open_window};
use common::{panic_of, show};
use di_b::Builder;

fn render_all(builder: Builder) -> String {
    let registry = builder.build();
    let cx = registry.cx();
    let window = support::block_on(open_window_async(cx, "main")).unwrap();
    window.render(cx)
}

#[test]
fn two_dependents_include_it_once() {
    let mut builder = Builder::new();
    b_logger::register(&mut builder, None);
    b_statusbar::register(&mut builder, None);
    assert_eq!(render_all(builder), "main 800x600 light accent=teal resizes=0 status[]");
}

#[test]
fn the_app_needs_not_know_it() {
    let mut builder = Builder::new();
    builder.include(b_theme::register);
    builder.include_with(b_logger::register, None::<Log>);
    assert_eq!(render_all(builder), "main 800x600 dark accent=teal resizes=0");
}

#[test]
fn a_registration_with_a_value_runs_once() {
    let mut builder = Builder::new();
    builder.include_with(b_logger::register, None::<Log>);
    let caught = panic_of("B: include_with of a registration with an argument, twice", || {
        builder.include_with(b_logger::register, None::<Log>);
    });
    assert!(caught.message.contains("mod_logger::register` ran at"));
}

#[test]
fn a_direct_call_and_an_include_collide() {
    // The function form keeps the plain call: a registration called directly has no identity,
    // so an `include` of the same function runs it again.
    let mut builder = Builder::new();
    b_palette::register(&mut builder);
    let caught = panic_of("B: a direct call, then an include of the same registration", || {
        b_logger::register(&mut builder, None);
    });
    assert!(caught.message.contains("already attached"));
    assert!(caught.message.contains("while `mod_palette::register` runs"));
    // `register` is `track_caller`, and `include` calls it through `FnOnce`: the place reported
    // for the second attach is inside di, not in a crate of the scenario.
    show("B: where the second attach is reported", &caught.location);
}

#[test]
fn require_is_checked_at_build() {
    let mut builder = Builder::new();
    builder.require(b_palette::register);
    let caught = panic_of("B: require without include", || {
        let _registry = builder.build();
    });
    assert!(caught.message.contains("`mod_palette::register` is required at"));
    assert!(caught.message.contains("it never ran"));

    let mut builder = Builder::new();
    builder.require(b_palette::register);
    builder.include(b_palette::register);
    let _registry = builder.build();
}

#[test]
fn disable_after_it_ran_panics() {
    let mut builder = Builder::new();
    b_logger::register(&mut builder, None);
    let caught = panic_of("B: disable after the registration ran", || {
        builder.disable(b_palette::register);
    });
    assert!(caught.message.contains("ran already"));
}

#[test]
fn disable_does_not_reach_a_direct_call() {
    let mut builder = Builder::new();
    builder.disable(b_theme::register);
    b_theme::register(&mut builder);
    let caught = panic_of("B: disable of a registration that is only called directly", || {
        let _registry = builder.build();
    });
    assert!(caught.message.contains("nothing tried to run it"));
}

#[test]
fn disable_of_a_required_registration_is_reported() {
    let mut builder = Builder::new();
    builder.disable(b_palette::register);
    builder.require(b_palette::register);
    b_logger::register(&mut builder, None);
    let caught = panic_of("B: disable of a required registration", || {
        let _registry = builder.build();
    });
    assert!(caught.message.contains("it is disabled at"));
}

#[test]
fn an_error_names_the_registration() {
    let mut builder = Builder::new();
    builder.include_with(b_db::register, "file:///nowhere".to_string());
    let registry = builder.build();
    let error = try_open_window(registry.cx(), "main").map(|_| ()).unwrap_err();
    assert_eq!(error.registered_by(), Some("mod_db::register"));
    assert!(error.is::<b_db::DbError>());
    show("B: di::Error of a registration run through include", &error);

    let mut builder = Builder::new();
    builder.include_with(b_db::register, "db://local".to_string());
    let registry = builder.build();
    let caught = panic_of("B: Cx::create meets a fallible mod registered through include", || {
        let _window = b_core::open_window(registry.cx(), "main");
    });
    assert!(caught.message.contains("by `mod_db::register`"));
}

#[test]
fn the_full_scenario_without_the_palette() {
    let mut builder = Builder::new();
    builder.disable(b_palette::register);
    b_theme::register(&mut builder);
    b_logger::register(&mut builder, None);
    b_statusbar::register(&mut builder, None);
    b_clock::register(&mut builder, None);
    b_db::register(&mut builder, "db://local".to_string());
    b_fetch::register(&mut builder, "en".to_string());
    assert_eq!(
        render_all(builder),
        "main 800x600 dark resizes=0 status[clock] db[db://local] dict[en]"
    );
}
