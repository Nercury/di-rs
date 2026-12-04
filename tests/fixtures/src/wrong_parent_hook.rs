//! A hook can only be registered for an event of the parent type its mod is attached to.
//! `Render` is an event of `Window`. Control: the mod is attached to `Window`. Rejected: the same
//! mod attached to `Panel`.

use di::{Builder, Plugin};
use editor_core::{Render, Window};

pub struct Panel {
    pub lines: u32,
}

pub struct Gauge(u32);

/// The mod crate of this fixture, registered as a plugin.
pub struct ModPlugin;

#[cfg(not(feature = "wrong_parent_hook"))]
impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        builder
            .attach(|_, _: &mut Window| Gauge(0))
            .on::<Render>(|_, _, gauge, render| render.out.push_str(&gauge.0.to_string()));
    }
}

#[cfg(feature = "wrong_parent_hook")]
impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        builder
            .attach(|_, _: &mut Panel| Gauge(0))
            .on::<Render>(|_, _, gauge, render| render.out.push_str(&gauge.0.to_string()));
    }
}
