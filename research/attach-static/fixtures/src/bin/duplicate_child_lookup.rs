//! Rejected: the logger is registered twice and its child is then reached by type.
//! Control: registered once.

use mod_logger::ResizeLog;

fn main() {
    let registry = di::Registry::new().with(core::register()).with(mod_logger::register(None));
    #[cfg(not(feature = "control"))]
    let registry = registry.with(mod_logger::register(None));

    let window = core::open_window(&registry, "main");
    let log: &ResizeLog = window.child();
    println!("{}", log.resizes);
}
