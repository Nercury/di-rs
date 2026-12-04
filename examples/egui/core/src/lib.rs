//! The base crate of the editor: a [`Workbench`] that holds open [`Document`]s, the events that
//! plugins hook, and the egui code that draws the window and emits those events.
//!
//! It knows no plugin. A document is plain data: no `Vec<Box<dyn Plugin>>`, no map of plugin
//! state. What plugins attach to a document rides along in its [`Scope`], which the workbench
//! keeps in a field, and dies when the document is closed.
//!
//! The events, and where the workbench emits them while it draws a frame:
//!
//! | Event | Parent | Kind | Emitted |
//! |---|---|---|---|
//! | [`Tick`] | `Document` | exclusive | at the start of every frame, on every open document |
//! | [`WorkbenchMenu`] | `Workbench` | exclusive | while the File or the View menu is open |
//! | [`DocumentMenu`] | `Document` | exclusive | while the Edit menu is open, on the active document |
//! | [`StatusItems`] | `Document` | shared | in the status bar, on the active document |
//! | [`DocumentPanels`] | `Document` | exclusive | before the text area, on the active document |
//! | [`Edited`] | `Document` | exclusive | after the text changed, by typing or by a menu entry |
//! | [`Closing`] | `Document` | exclusive | right before a document is dropped |

#![forbid(unsafe_code)]

use di::{Cx, Event, EventMut, Scope};
use egui::Ui;

/// Identifies an open document for as long as the workbench runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DocumentId(pub u64);

/// One open document, shown as a tab.
pub struct Document {
    pub id: DocumentId,
    pub title: String,
    pub text: String,
}

/// The application: the open documents and which one is shown.
pub struct Workbench {
    /// The egui context of the window, for plugins that change egui state (the theme, fonts).
    pub egui: egui::Context,
    documents: Vec<Scope<Document>>,
    active: usize,
    next_id: u64,
}

impl Workbench {
    pub fn new(egui: egui::Context) -> Workbench {
        Workbench {
            egui,
            documents: Vec::new(),
            active: 0,
            next_id: 1,
        }
    }

    /// Creates a document through the registry, so that every plugin attaches to it, and makes
    /// it the active one.
    pub fn open(
        &mut self,
        cx: Cx<'_>,
        title: impl Into<String>,
        text: impl Into<String>,
    ) -> DocumentId {
        let id = DocumentId(self.next_id);
        self.next_id += 1;
        let document = cx.create(Document {
            id,
            title: title.into(),
            text: text.into(),
        });
        self.documents.push(document);
        self.active = self.documents.len() - 1;
        id
    }

    /// Emits [`Closing`] on the document, then drops it together with what plugins attached to
    /// it. Returns whether the document was open.
    pub fn close(&mut self, cx: Cx<'_>, id: DocumentId) -> bool {
        let Some(index) = self.documents.iter().position(|document| document.id == id) else {
            return false;
        };
        cx.emit_mut::<Closing>(&mut self.documents[index], &mut ClosingArgs {});
        drop(self.documents.remove(index));
        if index < self.active || self.active >= self.documents.len() {
            self.active = self.active.saturating_sub(1);
        }
        true
    }

    /// Closes every document, newest first, each with its [`Closing`] event. The window calls
    /// this when it exits; dropping the workbench without it skips the `Closing` hooks.
    pub fn close_all(&mut self, cx: Cx<'_>) {
        while let Some(document) = self.documents.last() {
            let id = document.id;
            self.close(cx, id);
        }
    }

    pub fn documents(&self) -> &[Scope<Document>] {
        &self.documents
    }

    /// The open documents, mutable. Changing a document's text through this emits nothing: call
    /// [`edited`] afterwards so that plugins see the change.
    pub fn documents_mut(&mut self) -> &mut [Scope<Document>] {
        &mut self.documents
    }

    pub fn active(&self) -> Option<&Scope<Document>> {
        self.documents.get(self.active)
    }

    pub fn active_mut(&mut self) -> Option<&mut Scope<Document>> {
        self.documents.get_mut(self.active)
    }

    pub fn activate(&mut self, id: DocumentId) {
        if let Some(index) = self.documents.iter().position(|document| document.id == id) {
            self.active = index;
        }
    }
}

/// Tells the document's plugins that its text changed at time `now` (egui's input time, in
/// seconds).
pub fn edited(document: &mut Scope<Document>, cx: Cx<'_>, now: f64) {
    cx.emit_mut::<Edited>(document, &mut EditedArgs { now });
}

/// Emitted after the text of a document changed.
pub enum Edited {}

impl EventMut for Edited {
    type Parent = Document;
    type Args<'a> = EditedArgs;
}

#[non_exhaustive]
pub struct EditedArgs {
    /// egui's input time of the change, in seconds.
    pub now: f64,
}

/// Emitted on every open document at the start of every frame, the active one or not. A hook
/// may show a viewport (a window of its own) for its document here.
pub enum Tick {}

impl EventMut for Tick {
    type Parent = Document;
    type Args<'a> = TickArgs<'a>;
}

#[non_exhaustive]
pub struct TickArgs<'a> {
    /// egui's input time of this frame, in seconds.
    pub now: f64,
    /// For `request_repaint_after`: egui draws no frame while nothing happens, and a plugin
    /// that waits for a time asks for one. And for `show_viewport_immediate`.
    pub egui: &'a egui::Context,
    /// Set by a hook that changed the document's text; the workbench emits [`Edited`] after
    /// the tick when it is set, as for [`DocumentMenuArgs::edited`].
    pub edited: bool,
}

/// Emitted right before a document is dropped, while its plugins and its text are still there.
pub enum Closing {}

impl EventMut for Closing {
    type Parent = Document;
    type Args<'a> = ClosingArgs;
}

#[non_exhaustive]
pub struct ClosingArgs {}

/// The menus of the menu bar that plugins add entries to through [`WorkbenchMenu`]. The Edit
/// menu belongs to the active document and has an event of its own, [`DocumentMenu`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    File,
    View,
}

/// Emitted while a menu of the workbench is open: hooks add entries to `ui`.
pub enum WorkbenchMenu {}

impl EventMut for WorkbenchMenu {
    type Parent = Workbench;
    type Args<'a> = WorkbenchMenuArgs<'a>;
}

#[non_exhaustive]
pub struct WorkbenchMenuArgs<'a> {
    pub ui: &'a mut Ui,
    pub menu: Menu,
}

/// Emitted on the active document while the Edit menu is open: hooks add entries to `ui`.
pub enum DocumentMenu {}

impl EventMut for DocumentMenu {
    type Parent = Document;
    type Args<'a> = DocumentMenuArgs<'a>;
}

#[non_exhaustive]
pub struct DocumentMenuArgs<'a> {
    pub ui: &'a mut Ui,
    /// Set by a hook that changed the document's text. A hook cannot emit [`Edited`] itself,
    /// because it is not handed the document's scope; the workbench emits it after the menu
    /// when this is set.
    pub edited: bool,
}

/// Emitted on the active document while the status bar is drawn: hooks add labels to `ui`,
/// which lays them out from left to right. A shared event: hooks only read.
pub enum StatusItems {}

impl Event for StatusItems {
    type Parent = Document;
    type Args<'a> = StatusArgs<'a>;
}

#[non_exhaustive]
pub struct StatusArgs<'a> {
    pub ui: &'a mut Ui,
}

/// Emitted on the active document before its text area is drawn. `ui` is the window's root:
/// a hook adds a side panel there with `egui::Panel::right(..).show(ui, ..)`, or nothing.
pub enum DocumentPanels {}

impl EventMut for DocumentPanels {
    type Parent = Document;
    type Args<'a> = PanelArgs<'a>;
}

#[non_exhaustive]
pub struct PanelArgs<'a> {
    pub ui: &'a mut Ui,
}

/// What the window draws. It is on the scope, because the workbench's own plugins take part in
/// it through [`WorkbenchMenu`].
pub trait WorkbenchUi {
    /// Draws one frame into `ui`, the root of the window, and emits the events of the table in
    /// the crate documentation.
    fn show(&mut self, cx: Cx<'_>, ui: &mut Ui);
}

impl WorkbenchUi for Scope<Workbench> {
    fn show(&mut self, cx: Cx<'_>, ui: &mut Ui) {
        let now = ui.input(|input| input.time);
        let egui = ui.ctx().clone();
        for document in &mut self.documents {
            let mut tick = TickArgs {
                now,
                egui: &egui,
                edited: false,
            };
            cx.emit_mut::<Tick>(document, &mut tick);
            if tick.edited {
                edited(document, cx, now);
            }
        }

        let mut close = None;
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New").clicked() {
                        self.open(cx, "untitled", "");
                    }
                    if ui.button("Close").clicked() {
                        close = self.active().map(|document| document.id);
                    }
                    let menu = Menu::File;
                    cx.emit_mut::<WorkbenchMenu>(self, &mut WorkbenchMenuArgs { ui, menu });
                });
                ui.menu_button("Edit", |ui| {
                    let Some(document) = self.active_mut() else {
                        ui.label("No document");
                        return;
                    };
                    let mut args = DocumentMenuArgs { ui, edited: false };
                    cx.emit_mut::<DocumentMenu>(document, &mut args);
                    if args.edited {
                        edited(document, cx, now);
                    }
                });
                ui.menu_button("View", |ui| {
                    let menu = Menu::View;
                    cx.emit_mut::<WorkbenchMenu>(self, &mut WorkbenchMenuArgs { ui, menu });
                });
            });
        });

        egui::Panel::top("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                // Through the scope's `DerefMut` every field access borrows the whole scope;
                // through a plain `&mut Workbench` the fields borrow apart.
                let workbench: &mut Workbench = self;
                for (index, document) in workbench.documents.iter().enumerate() {
                    let shown = index == workbench.active;
                    if ui.selectable_label(shown, &document.title).clicked() {
                        workbench.active = index;
                    }
                    if ui.small_button("x").on_hover_text("Close").clicked() {
                        close = Some(document.id);
                    }
                }
            });
        });

        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| match self.active() {
                Some(document) => {
                    ui.label(&document.title);
                    cx.emit::<StatusItems>(document, &mut StatusArgs { ui });
                }
                None => {
                    ui.label("No document");
                }
            });
        });

        match self.active_mut() {
            Some(document) => {
                cx.emit_mut::<DocumentPanels>(document, &mut PanelArgs { ui });
                // Read before the text is borrowed: through `DerefMut` the borrow of one field
                // is a borrow of the whole scope.
                let id = document.id;
                egui::CentralPanel::default().show(ui, |ui| {
                    let text = egui::TextEdit::multiline(&mut document.text)
                        .id_salt(id)
                        .desired_width(f32::INFINITY);
                    let response = ui
                        .add_sized(ui.available_size(), text)
                        .accessible_name("Document text");
                    if response.changed() {
                        edited(document, cx, now);
                    }
                });
            }
            None => {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.label("No document is open. File > New opens one.");
                });
            }
        }

        if let Some(id) = close {
            self.close(cx, id);
        }
    }
}
