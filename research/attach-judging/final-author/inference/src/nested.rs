//! Hooks whose child is a nested scope: the mod of `Editor` attaches a `Scope<Gutter>`, and its
//! hooks emit on that scope, write to the gutter through it and reach the gutter's own children.

use di::{Builder, Cx, Event, EventMut, Scope};

pub struct Editor {
    pub name: String,
}

pub struct Gutter {
    pub width: u32,
}

/// The child of the mod of `Gutter`.
pub struct Marks(pub u32);

pub enum Typed {}

impl EventMut for Typed {
    type Parent = Editor;
    type Args<'a> = char;
}

pub enum Show {}

impl Event for Show {
    type Parent = Editor;
    type Args<'a> = String;
}

pub enum Widen {}

impl EventMut for Widen {
    type Parent = Gutter;
    type Args<'a> = u32;
}

pub enum Measure {}

impl Event for Measure {
    type Parent = Gutter;
    type Args<'a> = u32;
}

pub fn register(builder: &mut Builder) {
    // The mod of the nested parent.
    builder
        .attach(|_, _: &mut Gutter| Marks(0)) // ANNOTATION: the parent type
        .on_mut::<Widen>(|_, gutter, marks, by| {
            gutter.width += *by;
            marks.0 += 1;
        })
        .on::<Measure>(|_, gutter, marks, total| *total += gutter.width + marks.0);
    // The mod whose child is a scope.
    builder
        .attach(|cx, _: &mut Editor| cx.create(Gutter { width: 2 })) // ANNOTATION: the parent type
        .on_mut::<Typed>(|cx, editor, gutter, typed| {
            if *typed == '\n' {
                // Emit on the nested scope, with the context the hook was given.
                gutter.emit_mut::<Widen>(cx, &mut 1);
                // A child of the nested scope, by type.
                if let Some(marks) = gutter.child_mut::<Marks>() {
                    marks.0 += 10;
                }
                // The nested parent and its children at once.
                let (gutter, mut children) = gutter.parts();
                if let Some(marks) = children.get_mut::<Marks>() {
                    gutter.width += marks.0 / 11;
                }
            } else {
                // A field of the nested parent, through `DerefMut`.
                gutter.width += 0;
                editor.name.push(*typed);
            }
        })
        .on::<Show>(|cx, editor, gutter, out| {
            let mut total = 0;
            gutter.emit::<Measure>(cx, &mut total);
            out.push_str(&format!("{} width={} measured={total}", editor.name, gutter.width));
        });
}

pub fn typed(editor: &mut Scope<Editor>, cx: Cx<'_>, text: &str) {
    for mut character in text.chars() {
        editor.emit_mut::<Typed>(cx, &mut character);
    }
}

pub fn show(editor: &Scope<Editor>, cx: Cx<'_>) -> String {
    let mut out = String::new();
    editor.emit::<Show>(cx, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hooks_on_a_nested_scope_run() {
        let mut builder = Builder::new();
        register(&mut builder);
        let registry = builder.build();
        let cx = registry.cx();
        let mut editor = cx.create(Editor { name: String::new() });
        typed(&mut editor, cx, "ab\n");
        // Widen: width 2 + 1, marks 1; child_mut: marks 11; parts: width 3 + 11 / 11.
        assert_eq!(show(&editor, cx), "ab width=4 measured=15");
    }
}
