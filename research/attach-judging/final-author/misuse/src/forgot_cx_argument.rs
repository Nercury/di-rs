//! App author: a behaviour call without the context.

use di::Cx;
use editor_core::{WindowOps, open_window};

pub fn run(cx: Cx<'_>) -> String {
    let window = open_window(cx, "main");
    #[cfg(not(feature = "forgot_cx_argument"))]
    let text = window.render(cx);
    #[cfg(feature = "forgot_cx_argument")]
    let text = window.render();
    text
}
