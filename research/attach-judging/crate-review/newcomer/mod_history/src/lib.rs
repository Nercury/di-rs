//! Newcomer test, a stateful mod of `Note`: counts edits, keeps an undo stack, counts summaries.

use std::cell::Cell;

use di::{Cx, Scope};
use notes_core::{Edited, Note, NoteOps, Summarize};

#[must_use = "a history records only while it rides along with a note"]
pub struct History {
    /// Changes in a hook of an exclusive event: a plain field.
    pub edits: u32,
    undo: Vec<String>,
    /// Changes in a hook of a shared event: a `Cell`, as the docs say.
    summaries: Cell<u32>,
}

impl History {
    pub fn summaries(&self) -> u32 {
        self.summaries.get()
    }

    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }
}

#[track_caller]
pub fn register(builder: &mut di::Builder) {
    builder
        .attach(|_, _: &mut Note| History {
            edits: 0,
            undo: Vec::new(),
            summaries: Cell::new(0),
        })
        .on_mut::<Edited>(|_, _, history, edited| {
            history.edits += 1;
            history.undo.push(edited.before.to_string());
        })
        .on::<Summarize>(|_, _, history, summarize| {
            history.summaries.set(history.summaries.get() + 1);
            summarize.lines.push(format!(
                "history: edits={} summaries={}",
                history.edits,
                history.summaries.get()
            ));
        });
}

/// Behaviour of this mod that needs the scope: puts the previous body back. Returns whether
/// there was one.
///
/// Uses `Scope::child_mut` and the base crate's `edit` (this crate cannot construct
/// `EditedArgs`, so it cannot emit `Edited` itself).
pub fn undo(note: &mut Scope<Note>, cx: Cx<'_>) -> bool {
    let Some(history) = Scope::child_mut::<History>(note) else {
        return false;
    };
    let Some(previous) = history.undo.pop() else {
        return false;
    };
    note.edit(cx, &previous);
    // The edit pushed the body that was undone; an undo is not an edit to be undone again.
    if let Some(history) = Scope::child_mut::<History>(note) {
        history.undo.pop();
    }
    true
}

/// The same with `Scope::parts`: parent and child mutable at once, no event.
pub fn rename_with_edit_count(note: &mut Scope<Note>) {
    let (parent, mut children) = Scope::parts(note);
    if let Some(history) = children.get_mut::<History>() {
        parent.title = format!("{} (v{})", parent.title, history.edits);
    }
}
