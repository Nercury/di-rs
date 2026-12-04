//! Fallible and async constructors on attach-embedded-slot: error parameter and an async path
//! on its real registry (slot-try/di).
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

use di::{Host, Registry, Slot};
use editor_core::probe::Sink;
use editor_core::{Window, WindowMod, open_window};

/// F0. The scenario's crates, unchanged.
#[test]
fn f0_infallible_users_are_untouched() {
    let sink = Sink::default();
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    mod_logger::register(&mut registry, Some(sink.clone()));
    mod_statusbar::register(&mut registry, Some(sink.clone()));
    mod_clock::register(&mut registry, Some(sink.clone()));
    let mut window = open_window(&registry, "main");
    window.resize(1, 2);
    assert_eq!(window.render(), "[main] 1x2 dark resizes=1 status[clock]");
    drop(window);
    assert_eq!(*sink.borrow(), ["clock dropped", "statusbar dropped", "logger: closed after 1 resizes"]);
    assert_eq!(size_of::<Result<Window, !>>(), size_of::<Window>());
}

// A parent and a nested parent of the probe's own, so that the nesting mod can be written for
// a registry with an error parameter.
pub trait PanelMod: std::any::Any {
    fn describe(&self, _out: &mut String) {}
}
di::contract!(PanelMod);

pub struct Panel {
    mods: Slot<dyn PanelMod>,
    pub title: String,
    log: Sink,
}
impl Host for Panel {
    type Mod = dyn PanelMod;
    fn slot(&mut self) -> &mut Slot<dyn PanelMod> {
        &mut self.mods
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        // The parent's own Drop runs first, while its mods are alive (the build's x2).
        self.log.borrow_mut().push(format!("panel {} dropped", self.title));
    }
}
impl Panel {
    fn describe(&self) -> String {
        let mut out = self.title.clone();
        for m in self.mods.iter() {
            m.describe(&mut out);
        }
        out
    }
}

pub struct Gauge {
    mods: Slot,
    pub unit: String,
}
impl Host for Gauge {
    type Mod = dyn std::any::Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}
impl PanelMod for Gauge {
    fn describe(&self, out: &mut String) {
        out.push_str(&format!(" gauge[{}]", self.unit));
    }
}

struct Note(&'static str, Sink);
impl PanelMod for Note {}
impl Drop for Note {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("drop {}", self.0));
    }
}

#[derive(Debug, PartialEq)]
struct NoSensor;

fn registry(sink: &Sink, sensor: bool) -> Registry<NoSensor> {
    let mut registry = Registry::<NoSensor>::fallible();
    let s = sink.clone();
    registry.attach(move |_, _: &mut Panel| Note("first", s.clone()));
    // The nesting mod: it builds a Gauge, and a mod of Gauge may fail.
    registry.try_attach(|registry, _: &mut Panel| registry.try_build(|mods| Gauge { mods, unit: String::new() }));
    registry.try_attach(move |_, gauge: &mut Gauge| {
        if !sensor {
            return Err(NoSensor);
        }
        gauge.unit.push_str("rpm");
        Ok(())
    });
    registry
}

#[test]
fn f1_fallible_mod_two_levels_down() {
    let sink = Sink::default();
    let failed = registry(&sink, false).try_build(|mods| Panel { mods, title: "p".into(), log: sink.clone() }).map(|_| ());
    println!("F1 embedded-slot: error = {failed:?}; rollback = {:?}", sink.borrow());
    assert_eq!(failed, Err(NoSensor));
    assert_eq!(*sink.borrow(), ["panel p dropped", "drop first"]);

    let panel = registry(&sink, true).try_build(|mods| Panel { mods, title: "p".into(), log: sink.clone() }).unwrap();
    assert_eq!(panel.describe(), "p gauge[rpm]");
}

struct YieldOnce(bool);
impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            Poll::Pending
        }
    }
}

struct Badge;
impl WindowMod for Badge {
    fn render(&self, _window: &Window, out: &mut String) {
        out.push_str(" badge");
    }
}

/// F2. An async mod of the scenario's own Window, next to the unchanged sync mods.
#[test]
fn f2_async_mod_of_the_scenario_window() {
    let mut registry = Registry::new();
    mod_theme::register(&mut registry);
    mod_logger::register(&mut registry, None);
    registry.attach_async(async |_, window: &mut Window| {
        YieldOnce(false).await;
        window.title.push('*');
        Badge
    });
    // open_window is sync and belongs to the base crate; the async twin has to come from there
    // too, because only the base crate can construct a Window (its slot field is private).
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| open_window(&registry, "main").render()));
    println!("F2 embedded-slot: sync open_window with an async mod registered -> {}", if refused.is_err() { "panic" } else { "ok" });
    assert!(refused.is_err());

    let mut future = pin!(registry.build_async(|mods| editor_core::probe_window(mods, "main")));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(future.as_mut().poll(&mut cx).is_pending());
    let Poll::Ready(Ok(window)) = future.as_mut().poll(&mut cx) else { panic!("ready on the second poll") };
    assert_eq!(window.render(), "[main*] 800x600 dark resizes=0 badge");
}
