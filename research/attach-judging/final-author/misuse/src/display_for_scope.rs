//! Core author: wants `{}` to render a window with its mods. `Scope<Window>` is a type of `di`, so
//! another crate cannot implement a foreign trait for it, and `fmt` has no context anyway.
//! Control: an adapter that carries the scope and the context.

use std::fmt;

use di::{Cx, Scope};
use editor_core::{Window, WindowOps};

#[cfg(not(feature = "display_for_scope"))]
pub struct Shown<'a>(pub &'a Scope<Window>, pub Cx<'a>);

#[cfg(not(feature = "display_for_scope"))]
impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.render(self.1))
    }
}

#[cfg(feature = "display_for_scope")]
impl fmt::Display for Scope<Window> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.title)
    }
}
