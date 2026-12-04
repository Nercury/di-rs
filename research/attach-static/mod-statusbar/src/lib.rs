//! Defines [`StatusBar`] and attaches one to every `core::Window`.
//!
//! The status bar is created through the registry, so it is a parent type of its own and gets the
//! mods other crates register for it. This crate therefore registers two things: the declaration
//! of `StatusBar` as a parent type, and its mod of `Window`.

#![forbid(unsafe_code)]

pub use core::Sink;
use core::{Window, WindowMod};
use di::{Attach, Create, Mod, Parent, Scope};

pub struct StatusBar {
    pub segments: Vec<String>,
    drop_log: Option<Sink>,
}

impl StatusBar {
    /// An empty status bar. Test scaffolding: with a sink, it writes "statusbar" into it when
    /// dropped.
    pub fn new(drop_log: Option<Sink>) -> Self {
        StatusBar { segments: Vec::new(), drop_log }
    }

    /// Appends " status[seg1,seg2]".
    pub fn render(&self, out: &mut String) {
        out.push_str(" status[");
        for (i, segment) in self.segments.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(segment);
        }
        out.push(']');
    }
}

impl Drop for StatusBar {
    fn drop(&mut self) {
        if let Some(sink) = &self.drop_log {
            sink.borrow_mut().push("statusbar".to_string());
        }
    }
}

/// The mod of [`Window`]: creates a [`StatusBar`] through the registry and attaches it.
pub struct AttachStatusBar {
    drop_log: Option<Sink>,
}

/// The value riding along with a window: the status bar with the children of its own mods.
///
/// A type of this crate, because the orphan rule does not let this crate implement
/// `core::WindowMod` for `di::Scope<StatusBar, K>` itself.
pub struct Attached<K>(pub Scope<StatusBar, K>);

/// `C: Create<StatusBar, I>` is "the registry can create status bars"; `I` is that bound's index
/// parameter, passed on as this impl's own.
impl<C, I> Mod<Window, C, I> for AttachStatusBar
where
    C: Create<StatusBar, I>,
{
    type Child = Attached<C::Children>;

    fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
        Attached(cx.create(StatusBar::new(self.drop_log.clone())))
    }
}

impl<K> WindowMod for Attached<K> {
    fn render(&self, _window: &Window, out: &mut String) {
        self.0.render(out);
    }
}

/// This crate's registration: `StatusBar` as a parent type, then the mod of `Window`.
pub fn register(drop_log: Option<Sink>) -> (Parent<StatusBar>, Attach<Window, AttachStatusBar>) {
    (di::parent(), di::attach(AttachStatusBar { drop_log }))
}
