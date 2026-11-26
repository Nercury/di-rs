//! Router construction reports conflicts by panicking. This runs a builder closure and returns
//! the panic message instead of aborting the check run.

use std::panic::{self, UnwindSafe};

pub fn catch<R>(build: impl FnOnce() -> R + UnwindSafe) -> Result<R, String> {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(build);
    panic::set_hook(previous);
    result.map_err(|payload| {
        if let Some(message) = payload.downcast_ref::<String>() {
            message.clone()
        } else if let Some(message) = payload.downcast_ref::<&str>() {
            (*message).to_owned()
        } else {
            "<non-string panic payload>".to_owned()
        }
    })
}
