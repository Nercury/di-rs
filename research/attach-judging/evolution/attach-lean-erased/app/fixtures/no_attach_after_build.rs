// Registration ends when the builder turns into the registry: `Registry` has no `attach`, so no
// mod can be added once scopes may exist.
// Rejected build: attaches to the registry. Control (`--cfg control`): attaches to the builder.
#![allow(dead_code)]

#[path = "../../di/src/lib.rs"]
mod di;

#[cfg(not(control))]
pub fn late(builder: di::Builder) -> di::Registry {
    let registry = builder.build();
    registry.attach(|_, number: &mut u32| *number += 1);
    registry
}

#[cfg(control)]
pub fn late(mut builder: di::Builder) -> di::Registry {
    builder.attach(|_, number: &mut u32| *number += 1);
    builder.build()
}
