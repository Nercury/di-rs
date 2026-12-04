//! Control: the child keeps the depth. Rejected: the child keeps the `Cx` of its constructor.

use di::{Builder, Cx};
use editor_core::Window;

#[cfg(not(feature = "constructor_keeps_cx"))]
pub struct Keeper(u32);

#[cfg(not(feature = "constructor_keeps_cx"))]
pub fn register(builder: &mut Builder) {
    builder.attach(|cx, _: &mut Window| Keeper(cx.depth()));
}

#[cfg(feature = "constructor_keeps_cx")]
pub struct Keeper<'r>(Cx<'r>);

#[cfg(feature = "constructor_keeps_cx")]
pub fn register(builder: &mut Builder) {
    builder.attach(|cx, _: &mut Window| Keeper(cx));
}
