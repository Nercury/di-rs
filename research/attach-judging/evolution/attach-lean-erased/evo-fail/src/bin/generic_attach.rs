//! Must not compile: the sketch's `attach` called for a generic mode. The bounds that differ
//! per mode sit in helper traits, and for a closure type they cannot be written in a where clause.
use evo_threads::{Builder, Mode};

pub fn register<M: Mode>(builder: &mut Builder<M>) {
    builder.attach(|_, number: &mut u32| *number += 1);
}

fn main() {}
