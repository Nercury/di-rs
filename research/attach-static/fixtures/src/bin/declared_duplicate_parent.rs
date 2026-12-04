//! Variant `declared`. Rejected: the app's registry lists `Window` twice.
//! Control: once.

use di_declared as di;

struct Window;

#[cfg(not(feature = "control"))]
di::registry! {
    struct App {
        window: Window,
        main_window: Window,
    }
}

#[cfg(feature = "control")]
di::registry! {
    struct App {
        window: Window,
    }
}

fn main() {
    let _ = (App::new(), Window);
}
