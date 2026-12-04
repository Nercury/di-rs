//! Rejected: as `missing_child`, but the child's type is given by the binding and not by a
//! turbofish. The compiler then infers the type from the only child that is there and reports a
//! type mismatch instead of the missing child.
//! Control: the logger is registered.

use mod_logger::ResizeLog;

fn main() {
    let registry = di::Registry::new().with(core::register()).with(mod_theme::register());
    #[cfg(feature = "control")]
    let registry = registry.with(mod_logger::register(None));

    let window = core::open_window(&registry, "main");
    let log: &ResizeLog = window.child();
    println!("{}", log.resizes);
}
