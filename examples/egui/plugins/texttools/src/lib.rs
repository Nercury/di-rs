//! A plugin that keeps no state: it adds Edit > Uppercase, which changes the active document's
//! text, and File > New scratch note, which opens a document.
//!
//! Uppercase changes the text from inside a hook. A hook cannot emit [`Edited`] on the
//! document it runs for, so it reports the change through the menu's arguments and the
//! workbench emits `Edited` after the menu; the word count and the autosave then see it.
//!
//! [`Edited`]: editor_core::Edited

#![forbid(unsafe_code)]

use editor_core::{DocumentMenu, Menu, WorkbenchMenu};

/// Adds Edit > Uppercase and File > New scratch note.
pub struct TextToolsPlugin;

impl di::Plugin for TextToolsPlugin {
    fn register(self, builder: &mut di::Builder) {
        builder.on_mut::<DocumentMenu>(|_, document, menu| {
            if menu.ui.button("Uppercase").clicked() {
                document.text = document.text.to_uppercase();
                menu.edited = true;
            }
        });
        // A hook is handed a `Cx`, so it can create: the scratch note gets every plugin's state,
        // as a document opened by the workbench itself does.
        builder.on_mut::<WorkbenchMenu>(|cx, workbench, menu| {
            if menu.menu == Menu::File && menu.ui.button("New scratch note").clicked() {
                workbench.open(cx, "scratch", "");
            }
        });
    }
}
