//! Rendering emits a shared event and works through `&Scope<Window>`. Resizing emits an exclusive
//! event and needs `&mut Scope<Window>`. Control: render through a shared reference. Rejected:
//! resize through it.

use di::{Cx, Scope};
use editor_core::{Window, WindowOps};

#[cfg(not(feature = "exclusive_through_shared"))]
pub fn show(window: &Scope<Window>, cx: Cx<'_>) -> String {
    window.render(cx)
}

#[cfg(feature = "exclusive_through_shared")]
pub fn show(window: &Scope<Window>, cx: Cx<'_>) -> String {
    window.resize(cx, 1, 1);
    window.render(cx)
}
