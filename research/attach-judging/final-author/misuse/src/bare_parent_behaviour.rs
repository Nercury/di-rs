//! App author: the window is built by hand instead of through the registry, then used.

use di::Cx;
use editor_core::{Window, WindowOps};

pub fn run(cx: Cx<'_>) -> String {
    #[cfg(not(feature = "bare_parent_behaviour"))]
    let window = cx.create(Window::new("main"));
    #[cfg(feature = "bare_parent_behaviour")]
    let window = Window::new("main");
    window.render(cx)
}
