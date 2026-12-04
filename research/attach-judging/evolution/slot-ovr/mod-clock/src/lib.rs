//! A mod of a mod: it patches every [`StatusBar`] with a "clock" segment and attaches a
//! [`Clock`] to it. It depends on `mod-statusbar`, which does not know it.

#![forbid(unsafe_code)]

use di::Registry;
use editor_core::probe::{DropNote, Sink};
use mod_statusbar::StatusBar;

pub struct Clock {
    pub ticks: u64,
    #[allow(dead_code)] // held only to be dropped
    dropped: DropNote,
}

/// Adds the clock to every status bar. `drops` is test scaffolding: it is told when a clock is
/// dropped.
pub fn register(registry: &mut Registry, drops: Option<Sink>) {
    registry.attach(move |_, bar: &mut StatusBar| {
        bar.segments.push("clock".to_owned());
        Clock { ticks: 0, dropped: DropNote::new("clock", drops.as_ref()) }
    });
}
