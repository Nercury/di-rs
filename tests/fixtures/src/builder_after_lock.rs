//! `build` consumes the builder, so no builder is left to register in once a registry exists.
//! Control: the registration one line up, before `build`.

use di::{Builder, Registry};

#[cfg(not(feature = "builder_after_lock"))]
pub fn locked(mut builder: Builder) -> Registry {
    builder.attach(|_, number: &mut u32| *number += 1);
    let registry = builder.build();
    registry
}

#[cfg(feature = "builder_after_lock")]
pub fn locked(mut builder: Builder) -> Registry {
    let registry = builder.build();
    builder.attach(|_, number: &mut u32| *number += 1);
    registry
}
