//! The registration signature. Every mod crate of step 1 has `fn register(builder: &mut di::Builder)`
//! and the base crate takes `di::Cx<'_>`. R1 to R3: the scenario written against a registration
//! trait and a context trait instead (../scenario-trait): ONE set of crates serves an app without
//! errors and an app with errors, and no error type appears in any of their signatures.

use std::panic::{AssertUnwindSafe, catch_unwind};

use di::{Builder, Scope};
use registrar::{Attach, Infallible, Registrar};
use trait_core::{Log, WindowOps, open_window};

/// The scenario's four mods, registered into whatever builder the app has.
fn register_all(builder: &mut impl Registrar, log: &Log) {
    trait_theme::register(builder);
    trait_logger::register(builder, Some(log.clone()));
    trait_statusbar::register(builder, Some(log.clone()));
    trait_clock::register(builder, Some(log.clone()));
}

/// R1. An app without errors.
#[test]
fn r1_the_trait_crates_in_an_app_without_errors() {
    let log = Log::new();
    let mut builder = Builder::new();
    register_all(&mut builder, &log);
    let registry = builder.build();
    let cx = registry.cx();
    // The base crate's creation function returns a `Result` whose error is `!` here.
    let Ok(mut window) = open_window(cx, "main");
    assert_eq!(window.render(cx), "main 800x600 dark resizes=0 status[clock]");
    window.resize(cx, 1024, 768);
    window.resize(cx, 640, 480);
    assert_eq!(window.render(cx), "main 640x480 dark resizes=2 status[clock]");
    drop(window);
    assert_eq!(log.take(), ["clock dropped", "statusbar dropped", "logger: closed after 2 resizes"]);

    // An app that holds an infallible context still has the create of step 1.
    let plain: Scope<u8> = cx.create(7);
    assert_eq!(*plain, 7);
    let through_the_trait: Scope<u8> = Infallible::create(cx, 7);
    assert_eq!(*through_the_trait, 7);
}

#[derive(Debug, PartialEq)]
struct NoBattery;
#[derive(Debug, PartialEq)]
enum AppError {
    Power(NoBattery),
}
impl From<NoBattery> for AppError {
    fn from(error: NoBattery) -> Self {
        AppError::Power(error)
    }
}

/// A fallible mod written against the trait: the one bound that mentions an error is its own.
struct Battery;
fn register_battery<R: Registrar>(builder: &mut R, present: bool)
where
    R::Error: From<NoBattery>,
{
    builder.try_attach(move |_, bar: &mut trait_statusbar::StatusBar| {
        if !present {
            return Err(NoBattery);
        }
        bar.segments.push("battery".to_string());
        Ok(Battery)
    });
}

/// R2. An app with errors: the SAME crates, unchanged.
#[test]
fn r2_the_same_crates_in_an_app_with_errors() {
    let log = Log::new();
    let mut builder = Builder::<AppError>::fallible();
    register_all(&mut builder, &log);
    register_battery(&mut builder, false);
    let registry = builder.build();
    let failed = open_window(registry.cx(), "main").map(|_| ());
    assert_eq!(failed, Err(AppError::Power(NoBattery)));
    assert_eq!(log.take(), ["clock dropped", "statusbar dropped", "logger: closed after 0 resizes"]);

    let mut builder = Builder::<AppError>::fallible();
    register_all(&mut builder, &log);
    register_battery(&mut builder, true);
    let registry = builder.build();
    let cx = registry.cx();
    let mut window = open_window(cx, "main").unwrap();
    window.resize(cx, 3, 4);
    assert_eq!(window.render(cx), "main 3x4 dark resizes=1 status[clock,battery]");
}

/// R3. What the trait keeps of step 1: a second child of one type is still rejected where the
/// mod crate called `attach`, through the trait method.
#[test]
fn r3_the_duplicate_report_still_names_the_mod_crates_call_sites() {
    struct Panel;
    struct Badge;
    fn first(builder: &mut impl Registrar) {
        builder.attach(|_, _: &mut Panel| Badge).on::<Blink>(|_, _, _, count| *count += 1);
    }
    fn second(builder: &mut impl Registrar) {
        builder.attach(|_, _: &mut Panel| Badge);
    }
    enum Blink {}
    impl di::Event for Blink {
        type Parent = Panel;
        type Args<'a> = u32;
    }

    let mut builder = Builder::new();
    first(&mut builder);
    let rejected = catch_unwind(AssertUnwindSafe(|| second(&mut builder)));
    let message = rejected.err().and_then(|panic| panic.downcast_ref::<String>().cloned()).unwrap_or_default();
    println!("R3 registrar: {message}");
    let here = file!();
    assert_eq!(message.matches(here).count(), 2, "both call sites are in this file, not in the trait impl: {message}");
}
