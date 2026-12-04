//! Rejected: the app reaches the logger's `ResizeLog` on a window, and the logger's registration
//! was left out.
//! Control: the logger is registered.

use mod_logger::ResizeLog;

fn main() {
    let registry = di::Registry::new().with(core::register()).with(mod_theme::register());
    #[cfg(feature = "control")]
    let registry = registry.with(mod_logger::register(None));

    let window = core::open_window(&registry, "main");
    let log = window.child::<ResizeLog, _>();
    println!("{}", log.resizes);
}
