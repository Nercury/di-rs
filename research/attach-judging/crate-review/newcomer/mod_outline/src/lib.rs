//! Newcomer test, a mod of `Note` whose child is a parent itself: an `Outline`, created through
//! the context so that other crates can attach mods to outlines.

use di::{Event, EventMut, Scope};
use notes_core::{Edited, Note, Summarize};

pub struct Outline {
    pub headings: Vec<String>,
}

/// Exclusive event of `Outline`: emitted by this crate after the headings were rebuilt.
pub enum Rebuilt {}

impl EventMut for Rebuilt {
    type Parent = Outline;
    type Args<'a> = ();
}

/// Shared event of `Outline`: its mods add to the note's summary.
pub enum Describe {}

impl Event for Describe {
    type Parent = Outline;
    type Args<'a> = &'a mut Vec<String>;
}

/// The outline of `note`, under the name it has in the note's scope.
pub fn of(note: &Scope<Note>) -> Option<&Scope<Outline>> {
    Scope::child(note)
}

fn headings(body: &str) -> Vec<String> {
    body.lines()
        .filter_map(|line| line.strip_prefix("# "))
        .map(str::to_string)
        .collect()
}

#[track_caller]
pub fn register(builder: &mut di::Builder) {
    builder
        .attach(|cx, note: &mut Note| {
            cx.create(Outline {
                headings: headings(&note.body),
            })
        })
        // The outline does not hear the note's events by itself: this mod forwards them.
        .on_mut::<Edited>(|cx, note, outline, _| {
            outline.headings = headings(&note.body);
            cx.emit_mut::<Rebuilt>(outline, &mut ());
        })
        .on::<Summarize>(|cx, _, outline, summarize| {
            summarize
                .lines
                .push(format!("outline: {}", outline.headings.join(" / ")));
            cx.emit::<Describe>(outline, &mut summarize.lines);
        });
}
