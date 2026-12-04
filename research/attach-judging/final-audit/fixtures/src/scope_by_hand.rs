//! Control: a scope comes from a registry. Rejected: a scope written as a struct expression,
//! which would be a parent with children no registry attached.

use di::{Builder, Scope};

#[cfg(not(feature = "scope_by_hand"))]
pub fn scope() -> Scope<u8> {
    let registry = Builder::new().build();
    registry.cx().create(1u8)
}

#[cfg(feature = "scope_by_hand")]
pub fn scope() -> Scope<u8> {
    Scope { parent: 1u8, children: unreachable!() }
}
