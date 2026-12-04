//! A mod of `Window` that is itself a parent: every window gets a [`StatusBar`], and the status
//! bar is built through the registry, so it gets its own mods.
//!
//! The window does not know this type. It shows the segments because [`StatusBar`] implements
//! the window's contract. The status bar declares no contract of its own: its slot is erased,
//! its mods ride along and change it by patching `segments`.

#![forbid(unsafe_code)]

use di::{Host, Registry, Slot};
use editor_core::probe::{DropNote, Sink};
use editor_core::{Window, WindowMod};

pub struct StatusBar {
    // The first field, so that the status bar's mods are dropped before the fields below.
    mods: Slot,
    pub segments: Vec<String>,
    #[allow(dead_code)] // held only to be dropped
    dropped: DropNote,
}

impl StatusBar {
    /// The values riding along with this status bar.
    pub fn mods(&self) -> &Slot {
        &self.mods
    }
}

impl Host for StatusBar {
    type Mod = dyn std::any::Any;

    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}

impl WindowMod for StatusBar {
    fn render(&self, _window: &Window, out: &mut String) {
        out.push_str(" status[");
        for (index, segment) in self.segments.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(segment);
        }
        out.push(']');
    }
}

/// Attaches a [`StatusBar`] to every window. `drops` is test scaffolding: it is told when a
/// status bar is dropped.
pub fn register(registry: &mut Registry, drops: Option<Sink>) {
    registry.attach(move |registry, _: &mut Window| {
        registry.build(|mods| StatusBar {
            mods,
            segments: Vec::new(),
            dropped: DropNote::new("statusbar", drops.as_ref()),
        })
    });
}
