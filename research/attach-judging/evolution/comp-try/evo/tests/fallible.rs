//! Fallible constructors on attach-components: an error parameter on its real registry
//! (comp-try/di). The plan had to be split so that `Scope<P>` does not get the parameter.
use std::cell::RefCell;
use std::rc::Rc;

use di::{Registry, Scope};
use editor_core::{Render, Resized, Window, WindowOps, open_window};
use mod_statusbar::{StatusBar, StatusBarOps};

type Log = Rc<RefCell<Vec<String>>>;

/// F0. The scenario's crates, unchanged.
#[test]
fn f0_infallible_users_are_untouched() {
    let log = Log::default();
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    mod_logger::register(&mut registry, Some(log.clone()));
    mod_statusbar::register(&mut registry, Some(log.clone()));
    mod_clock::register(&mut registry, Some(log.clone()));
    let mut window = open_window(&registry, "main");
    window.resize(1, 2);
    assert_eq!(window.render(), "main 1x2 dark resizes=1 status[clock]");
    drop(window);
    assert_eq!(*log.borrow(), ["clock", "statusbar", "logger: closed after 1 resizes"]);
    assert_eq!(size_of::<Result<Scope<u64>, !>>(), size_of::<Scope<u64>>());
}

#[derive(Debug, PartialEq)]
struct NoTimeSource;
#[derive(Debug, PartialEq)]
enum AppError {
    Clock(NoTimeSource),
}
impl From<NoTimeSource> for AppError {
    fn from(error: NoTimeSource) -> Self {
        AppError::Clock(error)
    }
}

struct Note(&'static str, Log);
impl Drop for Note {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("drop {}", self.0));
    }
}

/// F1. Mods written for an app that may fail: generic over the registry's error parameter.
/// The base crate's `WindowOps for Scope<Window>` and the hooks are untouched: the scope type
/// carries no error parameter.
fn register_logger<X: 'static>(registry: &mut Registry<X>, log: &Log) {
    let log = log.clone();
    registry
        .attach(move |_, _: &mut Window| Note("logger", log.clone()))
        .on(|_, _note, render: &mut Render| render.out.push_str(" logged"));
}

fn register_statusbar<X: 'static>(registry: &mut Registry<X>) {
    registry
        .try_attach(|registry, _: &mut Window| registry.try_create(StatusBar::new(None)))
        .on(|_, bar: &mut Scope<StatusBar>, render: &mut Render| {
            render.out.push(' ');
            bar.render_into(&mut render.out);
        });
}

fn register_clock<X: From<NoTimeSource> + 'static>(registry: &mut Registry<X>, time_source: bool) {
    registry.try_attach(move |_, bar: &mut StatusBar| {
        if !time_source {
            return Err(NoTimeSource);
        }
        bar.segments.push("clock".to_string());
        Ok(7u8)
    });
}

#[test]
fn f1_fallible_component_two_levels_down() {
    let log = Log::default();
    let build = |time_source: bool| {
        let mut registry = Registry::<AppError>::fallible();
        register_logger(&mut registry, &log);
        register_statusbar(&mut registry);
        register_clock(&mut registry, time_source);
        registry
    };
    let failed = build(false).try_create(Window::new("main")).map(|_| ());
    println!("F1 components: error = {failed:?}; rollback = {:?}", log.borrow());
    assert_eq!(failed, Err(AppError::Clock(NoTimeSource)));
    assert_eq!(*log.borrow(), ["drop logger"]);

    let registry = build(true);
    let mut window: Scope<Window> = registry.try_create(Window::new("main")).unwrap();
    window.emit(&mut Resized::clone_for_probe());
    assert_eq!(window.render(), "main 800x600 light logged status[clock]");
}

/// `Resized` is non_exhaustive (only the base crate can construct it); the probe does not need it.
trait ProbeEvent {
    fn clone_for_probe() -> Unused;
}
struct Unused;
impl ProbeEvent for Resized {
    fn clone_for_probe() -> Unused {
        Unused
    }
}
