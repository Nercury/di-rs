//! A plugin that shows a document in a window of its own: Edit > Open in window. The window
//! stays open while its tab is in the background and closes with the tab.
//!
//! The window is an immediate egui viewport, drawn from the document's [`Tick`] hook with the
//! document and its [`Detached`] state borrowed from the scope. A deferred viewport would not
//! do: its callback is `Send + Sync + 'static`, and a document's scope can neither be moved
//! into it nor shared with it.
//!
//! Typing in the window changes the text inside a hook, which cannot emit [`Edited`] itself; it
//! sets `edited` in the tick's arguments and the workbench emits `Edited` after the tick.
//!
//! [`Edited`]: editor_core::Edited

#![forbid(unsafe_code)]

use di::Scope;
use editor_core::{Document, DocumentMenu, Tick};

/// Whether a document is shown in a window of its own.
#[derive(Debug, Default)]
pub struct Detached {
    pub open: bool,
}

/// The window state of `document`, if this plugin is registered.
pub fn of(document: &Scope<Document>) -> Option<&Detached> {
    Scope::child(document)
}

/// Adds Edit > Open in window to every document.
pub struct DetachPlugin;

impl di::Plugin for DetachPlugin {
    fn register(self, builder: &mut di::Builder) {
        builder
            .attach(|_, _: &mut Document| Detached::default())
            .on_mut::<DocumentMenu>(|_, _, detached, menu| {
                if menu.ui.button("Open in window").clicked() {
                    detached.open = true;
                }
            })
            .on_mut::<Tick>(|_, document, detached, tick| {
                if !detached.open {
                    return;
                }
                let id = egui::ViewportId::from_hash_of(("detached", document.id));
                let builder = egui::ViewportBuilder::default()
                    .with_title(format!("{} (window)", document.title))
                    .with_inner_size([420.0, 320.0]);
                let name = format!("{} window text", document.title);
                let edited = tick.egui.show_viewport_immediate(id, builder, |ui, _| {
                    if ui.input(|input| input.viewport().close_requested()) {
                        detached.open = false;
                    }
                    egui::CentralPanel::default()
                        .show(ui, |ui| {
                            let text = egui::TextEdit::multiline(&mut document.text).id_salt(id);
                            ui.add_sized(ui.available_size(), text)
                                .accessible_name(&name)
                                .changed()
                        })
                        .inner
                });
                tick.edited |= edited;
            });
    }
}
