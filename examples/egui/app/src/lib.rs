//! A small text editor in egui, put together from plugin crates with `di`.
//!
//! The workspace has the crates a plugin-based editor has:
//!
//! - `editor-core`, the base crate: a `Workbench` with open `Document`s as tabs, the events the
//!   window emits while it draws, and the egui code that draws it. It knows no plugin.
//! - Six plugin crates that `editor-core` does not know:
//!   - `plugin-wordcount`: a word count per document, shown in the status bar.
//!   - `plugin-autosave`: saves a document a while after its last edit and when its tab
//!     closes, shows "saved", "unsaved" or why a save failed, and adds File > Save all and
//!     View > Autosave after.
//!   - `plugin-find`: a find panel per document (Edit > Find, Ctrl+F) with a query of its own
//!     in every tab.
//!   - `plugin-theme`: the theme at startup and View > Dark mode.
//!   - `plugin-texttools`: Edit > Uppercase and File > New scratch note, without state.
//!   - `plugin-detach`: Edit > Open in window shows a document in a window of its own.
//! - This crate, the main crate: [`register_all`] adds every plugin to the builder, `main`
//!   locks the registry and opens the window. [`baseline`] has two of the plugins written
//!   without `di`, for comparison.
//!
//! What `di` does here: what a plugin keeps for a document (a count, a save state, a find
//! query, whether it has a window) is a child in the document's `di::Scope`. It is created when the document opens,
//! reached by the plugin's hooks without a map keyed by document, and dropped when the tab
//! closes, right after the `Closing` event.
//!
//! Run the window with `cargo +stable run -p egui-editor` from the workspace directory
//! (`examples/egui`). Autosaved documents go to `di-egui-editor` in the system's temporary
//! directory. `cargo +stable test` drives the same window headless: the tests feed
//! `egui::Context::run_ui` synthetic input and find widgets through egui's AccessKit tree.

#![forbid(unsafe_code)]

use di::{Builder, Cx, Scope};
use editor_core::{Workbench, WorkbenchUi};
use plugin_autosave::{AutosavePlugin, Settings, Store};
use plugin_detach::DetachPlugin;
use plugin_find::FindPlugin;
use plugin_texttools::TextToolsPlugin;
use plugin_theme::ThemePlugin;
use plugin_wordcount::WordCountPlugin;

pub mod baseline;

/// The text of the document the editor opens with.
pub const WELCOME: &str = "Welcome to the di editor.\n\nEvery plugin of this editor keeps its \
                           state per document.\n";

/// Adds every plugin. The order is the order of their entries in the menus and of their items
/// in the status bar.
pub fn register_all(builder: &mut Builder, store: &Store, autosave: &Settings) {
    builder.add(ThemePlugin { dark: true });
    builder.add(WordCountPlugin);
    builder.add(AutosavePlugin {
        store: store.clone(),
        settings: autosave.clone(),
    });
    builder.add(FindPlugin);
    builder.add(TextToolsPlugin);
    builder.add(DetachPlugin);
}

/// The editor window: the workbench and the context of the registry it was created through.
///
/// It borrows the registry. eframe accepts an app that borrows (its `AppCreator` is not
/// `'static`), so `main` keeps the registry in a local.
pub struct EditorApp<'r> {
    cx: Cx<'r>,
    workbench: Scope<Workbench>,
}

impl<'r> EditorApp<'r> {
    /// A workbench for the window of `egui`, with the welcome document open.
    pub fn new(cx: Cx<'r>, egui: egui::Context) -> EditorApp<'r> {
        let mut workbench = cx.create(Workbench::new(egui));
        workbench.open(cx, "welcome.txt", WELCOME);
        EditorApp { cx, workbench }
    }

    pub fn cx(&self) -> Cx<'r> {
        self.cx
    }

    pub fn workbench(&self) -> &Scope<Workbench> {
        &self.workbench
    }

    pub fn workbench_mut(&mut self) -> &mut Scope<Workbench> {
        &mut self.workbench
    }

    /// Draws one frame into the root `ui` of the window.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.workbench.show(self.cx, ui);
    }

    /// Closes every document with its `Closing` event, which saves what is unsaved.
    pub fn exit(&mut self) {
        self.workbench.close_all(self.cx);
    }
}

impl eframe::App for EditorApp<'_> {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn on_exit(&mut self) {
        self.exit();
    }
}
