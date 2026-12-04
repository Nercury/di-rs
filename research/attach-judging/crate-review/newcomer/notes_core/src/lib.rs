//! Newcomer test, base crate: one parent type (`Note`) and two events, written from README.md,
//! the crate docs and `examples/editor.rs` alone.

use di::{Cx, Event, EventMut, Scope};

/// Plain data. Knows no mod.
pub struct Note {
    pub title: String,
    pub body: String,
}

/// Exclusive event: emitted after the body of a note was replaced.
pub enum Edited {}

impl EventMut for Edited {
    type Parent = Note;
    type Args<'a> = EditedArgs<'a>;
}

/// Only this crate constructs it, so every `Edited` starts in [`NoteOps::edit`].
#[non_exhaustive]
pub struct EditedArgs<'a> {
    /// The body before the edit, lent for the emit.
    pub before: &'a str,
}

/// Shared event: emitted while a note is summarized.
pub enum Summarize {}

impl Event for Summarize {
    type Parent = Note;
    type Args<'a> = SummarizeArgs<'a>;
}

#[non_exhaustive]
pub struct SummarizeArgs<'a> {
    /// One line per contributor.
    pub lines: &'a mut Vec<String>,
}

pub fn open(cx: Cx<'_>, title: &str, body: &str) -> Scope<Note> {
    cx.create(Note {
        title: title.to_string(),
        body: body.to_string(),
    })
}

/// The behaviour mods take part in, on the scope.
pub trait NoteOps {
    fn edit(&mut self, cx: Cx<'_>, body: &str);
    fn summary(&self, cx: Cx<'_>) -> Vec<String>;
}

impl NoteOps for Scope<Note> {
    fn edit(&mut self, cx: Cx<'_>, body: &str) {
        let before = std::mem::replace(&mut self.body, body.to_string());
        cx.emit_mut::<Edited>(self, &mut EditedArgs { before: &before });
    }

    fn summary(&self, cx: Cx<'_>) -> Vec<String> {
        let mut lines = vec![format!("{}: {} bytes", self.title, self.body.len())];
        cx.emit::<Summarize>(self, &mut SummarizeArgs { lines: &mut lines });
        lines
    }
}
