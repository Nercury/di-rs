//! judge probe: a third crate that gives core's `Window` a patch point core did not plan. It
//! neither defines `Window` nor knows any mod: it adds an exclusive event that is emitted after
//! the window rendered, and the behaviour that emits it.
#![forbid(unsafe_code)]

use di::{Cx, EventMut, Scope};
use editor_core::{Window, WindowOps};

/// Emitted after a window rendered, through `&mut Scope<Window>`: hooks may change their child.
pub enum Rendered {}

impl EventMut for Rendered {
    type Parent = Window;
    type Args<'a> = RenderedArgs<'a>;
}

#[non_exhaustive]
pub struct RenderedArgs<'a> {
    pub out: &'a mut String,
}

pub trait RepaintOps {
    /// Core's rendering, then the hooks of [`Rendered`].
    fn repaint(&mut self, cx: Cx<'_>) -> String;
}

impl RepaintOps for Scope<Window> {
    fn repaint(&mut self, cx: Cx<'_>) -> String {
        let mut out = self.render(cx);
        self.emit_mut::<Rendered>(cx, &mut RenderedArgs { out: &mut out });
        out
    }
}
