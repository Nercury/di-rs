//! Two of the plugins, the word count and the autosave, written without `di`, the way a plain
//! egui app commonly takes plugins: the base declares a trait with one method per hook, a
//! plugin implements it and registers a factory, and the workbench keeps next to every document
//! the plugin objects that the factories made for it.
//!
//! It covers the document level only: no menus, no panels, no workbench-level plugins. For what
//! it covers it is as long as the `di` version, and the per-document state lives and dies with
//! the document here too. What differs:
//!
//! - The set of hooks is the trait's methods, so only the base crate adds a hook. With `di` any
//!   crate declares an event and any other crate hooks it.
//! - The workbench keeps the plugin objects itself (`OpenDocument::plugins`) and calls every
//!   hook in a loop. With `di` the document is plain data and the scope keeps and calls them.
//! - A plugin's state is found by a downcast over the list; `di` does the same lookup by type,
//!   in `Scope::child`.
//! - Nothing here has to be `Send + Sync`: the autosave store is an `Rc<RefCell<..>>`. With `di`
//!   what the registered closures capture is shared through an `Arc` with a lock.
//! - The plugin objects are dropped in the order of the `Vec`, oldest first; `di` drops the
//!   children of a scope newest first.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

pub struct Document {
    pub title: String,
    pub text: String,
}

/// Every hook a document plugin can have. Each has a default, so a new hook does not break the
/// plugins that ignore it.
pub trait DocumentPlugin: Any {
    fn edited(&mut self, _document: &Document, _now: f64) {}
    fn tick(&mut self, _document: &Document, _now: f64, _egui: &egui::Context) {}
    fn closing(&mut self, _document: &Document) {}
    fn status(&self, _document: &Document, _ui: &mut egui::Ui) {}
}

/// Makes a plugin's object for a document that opens.
pub type Factory = Box<dyn Fn(&Document) -> Box<dyn DocumentPlugin>>;

/// A document and the plugin objects made for it.
pub struct OpenDocument {
    pub document: Document,
    plugins: Vec<Box<dyn DocumentPlugin>>,
}

impl OpenDocument {
    /// The plugin object of type `T`, if one was made for this document.
    pub fn plugin<T: DocumentPlugin>(&self) -> Option<&T> {
        self.plugins
            .iter()
            .find_map(|plugin| (plugin.as_ref() as &dyn Any).downcast_ref())
    }
}

#[derive(Default)]
pub struct Workbench {
    factories: Vec<Factory>,
    documents: Vec<OpenDocument>,
}

impl Workbench {
    pub fn register(&mut self, factory: impl Fn(&Document) -> Box<dyn DocumentPlugin> + 'static) {
        self.factories.push(Box::new(factory));
    }

    pub fn open(&mut self, title: &str, text: &str) -> usize {
        let document = Document {
            title: title.to_string(),
            text: text.to_string(),
        };
        let plugins = self.factories.iter().map(|make| make(&document)).collect();
        self.documents.push(OpenDocument { document, plugins });
        self.documents.len() - 1
    }

    pub fn documents(&self) -> &[OpenDocument] {
        &self.documents
    }

    /// Changes the text of document `index` and tells its plugins.
    pub fn edit(&mut self, index: usize, now: f64, change: impl FnOnce(&mut String)) {
        let open = &mut self.documents[index];
        change(&mut open.document.text);
        for plugin in &mut open.plugins {
            plugin.edited(&open.document, now);
        }
    }

    pub fn tick(&mut self, now: f64, egui: &egui::Context) {
        for open in &mut self.documents {
            for plugin in &mut open.plugins {
                plugin.tick(&open.document, now, egui);
            }
        }
    }

    pub fn close(&mut self, index: usize) {
        let mut open = self.documents.remove(index);
        for plugin in &mut open.plugins {
            plugin.closing(&open.document);
        }
    }

    pub fn status(&self, index: usize, ui: &mut egui::Ui) {
        let open = &self.documents[index];
        ui.label(&open.document.title);
        for plugin in &open.plugins {
            plugin.status(&open.document, ui);
        }
    }
}

pub struct WordCount {
    pub words: usize,
}

impl DocumentPlugin for WordCount {
    fn edited(&mut self, document: &Document, _now: f64) {
        self.words = document.text.split_whitespace().count();
    }

    fn status(&self, _document: &Document, ui: &mut egui::Ui) {
        ui.label(format!("{} words", self.words));
    }
}

pub fn register_wordcount(workbench: &mut Workbench) {
    workbench.register(|document| {
        Box::new(WordCount {
            words: document.text.split_whitespace().count(),
        })
    });
}

/// Saved texts by title. Single-threaded: an `Rc`, no lock.
pub type Store = Rc<RefCell<BTreeMap<String, String>>>;

pub struct Autosave {
    store: Store,
    delay: f64,
    dirty_since: Option<f64>,
}

impl Autosave {
    pub fn is_dirty(&self) -> bool {
        self.dirty_since.is_some()
    }

    fn flush(&mut self, document: &Document) {
        if self.dirty_since.take().is_some() {
            let mut store = self.store.borrow_mut();
            store.insert(document.title.clone(), document.text.clone());
        }
    }
}

impl DocumentPlugin for Autosave {
    fn edited(&mut self, _document: &Document, now: f64) {
        self.dirty_since = Some(now);
    }

    fn tick(&mut self, document: &Document, now: f64, egui: &egui::Context) {
        let Some(since) = self.dirty_since else {
            return;
        };
        if now >= since + self.delay {
            self.flush(document);
        } else {
            egui.request_repaint_after(Duration::from_secs_f64(since + self.delay - now));
        }
    }

    fn closing(&mut self, document: &Document) {
        self.flush(document);
    }

    fn status(&self, _document: &Document, ui: &mut egui::Ui) {
        ui.label(if self.is_dirty() { "unsaved" } else { "saved" });
    }
}

pub fn register_autosave(workbench: &mut Workbench, store: &Store, delay: Duration) {
    let store = Rc::clone(store);
    let delay = delay.as_secs_f64();
    workbench.register(move |_| {
        Box::new(Autosave {
            store: Rc::clone(&store),
            delay,
            dirty_since: None,
        })
    });
}
