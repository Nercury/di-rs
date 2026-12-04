//! The lock: a registry and a context have nothing that registers, also not under the names
//! the builder uses. Control: the builder registers.

use di::{Builder, Registry};

pub struct Doc(pub u64);

#[cfg(not(feature = "registry_registers"))]
pub fn late() -> Registry {
    let mut builder = Builder::new();
    builder.attach(|_, doc: &mut Doc| doc.0 += 1);
    builder.max_depth(3);
    builder.build()
}

#[cfg(feature = "registry_registers")]
pub fn late() -> Registry {
    let mut registry = Builder::new().build();
    registry.attach(|_, doc: &mut Doc| doc.0 += 1);
    registry.cx().attach(|_, doc: &mut Doc| doc.0 += 1);
    registry.max_depth(3);
    registry
}
