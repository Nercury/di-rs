//! Variant `declared`. Rejected: a mod of `Panel` is registered, and the app's registry declares
//! no `Panel`.
//! Control: the registry declares it.

use di_declared::{self as di, Mod};

struct Window;
struct Panel;

struct Border;

impl<C> Mod<Panel, C> for Border {
    type Child = ();

    fn attach(&self, _panel: &mut Panel, _cx: &C) {}
}

#[cfg(not(feature = "control"))]
di::registry! {
    struct App {
        window: Window,
    }
}

#[cfg(feature = "control")]
di::registry! {
    struct App {
        window: Window,
        panel: Panel,
    }
}

fn main() {
    let registry = App::new().with(di::attach::<Panel, _>(Border));
    let _ = (registry, Window, Panel);
}
