//! App author: the extension trait that carries the window's behaviour is not imported.

use di::Cx;
#[cfg(not(feature = "no_trait_import"))]
use editor_core::WindowOps;
use editor_core::open_window;

pub fn run(cx: Cx<'_>) -> String {
    let mut window = open_window(cx, "main");
    window.resize(cx, 1, 1);
    window.render(cx)
}
