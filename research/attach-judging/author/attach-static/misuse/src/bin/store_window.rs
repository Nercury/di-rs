// The app wants to keep a window and the registry in a struct without spelling the list.
use core::Window;
use di::{Registry, Scope};

struct Editor {
    registry: Registry,
    window: Scope<Window, ()>,
}

fn main() {
    let registry = Registry::new().with(core::register()).with(mod_theme::register());
    let window = core::open_window(&registry, "main");
    let _editor = Editor { registry, window };
}
