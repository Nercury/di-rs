//! Registration ends when the builder turns into the registry: `Registry` has no method that
//! registers. Control: the same registration on the builder, before `build`.

use di::{Builder, Registry};

#[cfg(not(feature = "register_after_lock"))]
pub fn locked(mut builder: Builder) -> Registry {
    builder.attach(|_, number: &mut u32| *number += 1);
    builder.build()
}

#[cfg(feature = "register_after_lock")]
pub fn locked(builder: Builder) -> Registry {
    let registry = builder.build();
    registry.attach(|_, number: &mut u32| *number += 1);
    registry
}
