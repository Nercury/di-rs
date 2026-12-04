//! Arguments that borrow. One parent, three events with awkward arguments, one mod that hooks
//! all three, and hooks without a value for two of them.

use std::fmt::Write;

use di::{Builder, Cx, Event, EventMut, Scope};

pub struct Panel {
    pub lines: Vec<String>,
}

/// The arguments are a reference themselves.
pub enum Paint {}

impl Event for Paint {
    type Parent = Panel;
    type Args<'a> = &'a mut String;
}

/// The arguments hold two borrows, one of them a trait object.
pub enum Draw {}

impl Event for Draw {
    type Parent = Panel;
    type Args<'a> = DrawArgs<'a>;
}

pub struct DrawArgs<'a> {
    pub clip: &'a str,
    pub out: &'a mut dyn Write,
}

/// Exclusive; the arguments lend a slice and collect owned and borrowed results.
pub enum Edit {}

impl EventMut for Edit {
    type Parent = Panel;
    type Args<'a> = EditArgs<'a>;
}

pub struct EditArgs<'a> {
    pub inserted: &'a str,
    pub notes: Vec<String>,
    pub seen: Vec<&'a str>,
}

pub struct Cursor {
    pub line: usize,
}

pub fn register(builder: &mut Builder) {
    builder
        .attach(|_, panel: &mut Panel| Cursor { line: panel.lines.len() }) // ANNOTATION: the parent type
        .on::<Paint>(|_, panel, cursor, out| {
            let _ = write!(out, "{}/{}", cursor.line, panel.lines.len());
        })
        .on::<Draw>(|_, _, cursor, draw| {
            let _ = write!(draw.out, "[{}:{}]", draw.clip, cursor.line);
        })
        .on_mut::<Edit>(|_, panel, cursor, edit| {
            panel.lines.push(edit.inserted.to_string());
            cursor.line += 1;
            edit.notes.push(format!("cursor at {}", cursor.line));
            // A borrow that lives as long as the arguments can be collected.
            edit.seen.push(edit.inserted);
        });
    builder.on::<Paint>(|_, panel, out| out.push_str(if panel.lines.is_empty() { " empty" } else { " full" }));
    builder.on_mut::<Edit>(|_, panel, edit| edit.notes.push(format!("{} lines", panel.lines.len())));
}

pub fn paint(panel: &Scope<Panel>, cx: Cx<'_>) -> String {
    let mut out = String::new();
    // Arguments that are a bare reference are passed as `&mut &mut`.
    panel.emit::<Paint>(cx, &mut &mut out);
    out
}

pub fn draw(panel: &Scope<Panel>, cx: Cx<'_>, clip: &str) -> String {
    let mut out = String::new();
    panel.emit::<Draw>(cx, &mut DrawArgs { clip, out: &mut out });
    out
}

pub fn edit<'a>(panel: &mut Scope<Panel>, cx: Cx<'_>, inserted: &'a str) -> (Vec<String>, Vec<&'a str>) {
    let mut args = EditArgs { inserted, notes: Vec::new(), seen: Vec::new() };
    panel.emit_mut::<Edit>(cx, &mut args);
    (args.notes, args.seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hooks_with_borrowing_arguments_run() {
        let mut builder = Builder::new();
        register(&mut builder);
        let registry = builder.build();
        let cx = registry.cx();
        let mut panel = cx.create(Panel { lines: Vec::new() });
        assert_eq!(paint(&panel, cx), "0/0 empty");
        let text = String::from("hello");
        let (notes, seen) = edit(&mut panel, cx, &text);
        assert_eq!(notes, ["cursor at 1", "1 lines"]);
        assert_eq!(seen, ["hello"]);
        assert_eq!(paint(&panel, cx), "1/1 full");
        assert_eq!(draw(&panel, cx, "clip"), "[clip:1]");
    }
}
