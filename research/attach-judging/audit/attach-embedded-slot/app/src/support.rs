//! Helpers shared by the checks.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;

use di::Registry;
use editor_core::probe::Sink;

/// The result of a check: `Err` says why it failed.
pub type Outcome = Result<(), String>;

/// Fails the surrounding check with a message unless the condition holds.
macro_rules! ensure {
    ($condition:expr, $($why:tt)+) => {
        if !$condition {
            return Err(format!($($why)+));
        }
    };
}
pub(crate) use ensure;

/// The registrations of the scenario in the app's order, all writing to one sink.
pub fn register_all(registry: &mut Registry, sink: &Sink) {
    mod_theme::register(registry);
    mod_logger::register(registry, Some(sink.clone()));
    mod_statusbar::register(registry, Some(sink.clone()));
    mod_clock::register(registry, Some(sink.clone()));
}

/// What the sink holds now.
pub fn lines(sink: &Sink) -> Vec<String> {
    sink.borrow().clone()
}

/// Runs `f`, which is expected to panic, and returns the panic message, or `None` if it did not
/// panic. The panic hook is silenced meanwhile so that an expected panic prints nothing.
pub fn panic_message(f: impl FnOnce()) -> Option<String> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = catch_unwind(AssertUnwindSafe(f));
    std::panic::set_hook(hook);
    let payload = result.err()?;
    let text = payload.downcast_ref::<String>().cloned();
    Some(text.or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string())).unwrap_or_default())
}

/// Runs `cargo tree` on this workspace with the cargo that built the app.
pub fn cargo_tree(args: &[&str]) -> Result<String, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.toml");
    let output = Command::new(&cargo)
        .args(["tree", "--offline", "--manifest-path", manifest])
        .args(args)
        .output()
        .map_err(|error| format!("cannot run {cargo:?}: {error}"))?;
    ensure!(output.status.success(), "cargo tree failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
