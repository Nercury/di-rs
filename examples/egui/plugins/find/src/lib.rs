//! A plugin that adds a find panel to every document: Edit > Find or Ctrl+F opens it on the
//! right of the text, and it shows how often the query occurs in the text.
//!
//! The panel's state is per document. Each tab keeps its own query and whether its panel is
//! open; switching tabs switches the panel, and closing a tab drops its find state.

#![forbid(unsafe_code)]

use di::Scope;
use editor_core::{Document, DocumentMenu, DocumentPanels, Edited};
use egui::{Key, KeyboardShortcut, Modifiers};

const SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);

/// The find state of one document.
#[derive(Debug, Default)]
pub struct Find {
    pub open: bool,
    pub query: String,
    /// How often `query` occurs in the document's text.
    pub matches: usize,
    /// Set when the panel opens, so that the query field takes the keyboard focus once.
    focus: bool,
}

impl Find {
    fn show(&mut self) {
        self.open = true;
        self.focus = true;
    }

    fn count(&mut self, text: &str) {
        self.matches = if self.query.is_empty() {
            0
        } else {
            text.matches(self.query.as_str()).count()
        };
    }
}

/// The find state of `document`, if this plugin is registered.
pub fn of(document: &Scope<Document>) -> Option<&Find> {
    Scope::child(document)
}

/// Adds the find panel to every document.
pub struct FindPlugin;

impl di::Plugin for FindPlugin {
    fn register(self, builder: &mut di::Builder) {
        builder
            .attach(|_, _: &mut Document| Find::default())
            .on_mut::<Edited>(|_, document, find, _| find.count(&document.text))
            .on_mut::<DocumentMenu>(|_, _, find, menu| {
                let shortcut = menu.ui.ctx().format_shortcut(&SHORTCUT);
                let entry = egui::Button::new("Find").shortcut_text(shortcut);
                if menu.ui.add(entry).clicked() {
                    find.show();
                }
            })
            .on_mut::<DocumentPanels>(|_, document, find, panels| {
                if panels
                    .ui
                    .input_mut(|input| input.consume_shortcut(&SHORTCUT))
                {
                    find.show();
                }
                if !find.open {
                    return;
                }
                egui::Panel::right("find").show(panels.ui, |ui| {
                    ui.heading("Find");
                    let field = ui
                        .text_edit_singleline(&mut find.query)
                        .accessible_name("Find query");
                    if std::mem::take(&mut find.focus) {
                        field.request_focus();
                    }
                    if field.changed() {
                        find.count(&document.text);
                    }
                    ui.label(format!("{} matches", find.matches));
                    if ui.button("Close find").clicked() {
                        find.open = false;
                    }
                });
            });
    }
}
