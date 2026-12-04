//! What plugins attach to documents, and when it goes away, checked without drawing.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use di::{Builder, Plugin, Scope};
use editor_core::{Closing, Document, edited};
use egui_editor::{EditorApp, register_all};
use plugin_autosave::{Settings, Store};
use plugin_wordcount::WordCount;

/// The lines a [`Probe`] writes.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn push(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// A plugin of this test: writes when its `Closing` hook runs and when it is dropped.
struct Probe {
    title: String,
    log: Log,
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.log.push(format!("{} dropped", self.title));
    }
}

/// Attaches a [`Probe`] to every document.
struct ProbePlugin {
    log: Log,
}

impl Plugin for ProbePlugin {
    fn register(self, builder: &mut Builder) {
        let ProbePlugin { log } = self;
        builder
            .attach(move |_, document: &mut Document| Probe {
                title: document.title.clone(),
                log: log.clone(),
            })
            .on_mut::<Closing>(|_, document, probe, _| {
                probe.log.push(format!("{} closing", document.title));
            });
    }
}

fn registry(store: &Store, log: &Log) -> di::Registry {
    let mut builder = Builder::new();
    register_all(&mut builder, store, &Settings::new(Duration::from_secs(2)));
    builder.add(ProbePlugin { log: log.clone() });
    builder.build()
}

#[test]
fn closing_a_document_runs_its_closing_hooks_then_drops_its_state() {
    let (store, log) = (Store::in_memory(), Log::default());
    let registry = registry(&store, &log);
    let cx = registry.cx();
    let mut app = EditorApp::new(cx, egui::Context::default());
    let workbench = app.workbench_mut();
    let notes = workbench.open(cx, "notes", "a b c");

    workbench.close(cx, notes);

    assert_eq!(log.take(), ["notes closing", "notes dropped"]);
    assert_eq!(workbench.documents().len(), 1);
    assert_eq!(workbench.documents()[0].title, "welcome.txt");
}

#[test]
fn every_document_carries_a_child_per_plugin_with_state() {
    let (store, log) = (Store::in_memory(), Log::default());
    let registry = registry(&store, &log);
    let app = EditorApp::new(registry.cx(), egui::Context::default());
    let welcome = app.workbench().active().unwrap();

    // plugin-wordcount, plugin-autosave, plugin-find, plugin-detach and the probe;
    // plugin-texttools keeps nothing.
    assert_eq!(Scope::child_count(welcome), 5);
    assert_eq!(plugin_wordcount::of(welcome).unwrap().words, 15);
    assert!(!plugin_autosave::of(welcome).unwrap().is_dirty());
    assert!(!plugin_find::of(welcome).unwrap().open);
    // plugin-theme's child is on the workbench, not on documents.
    assert!(plugin_theme::of(app.workbench()).unwrap().dark);
}

#[test]
fn a_change_made_through_the_scope_reaches_plugins_only_through_edited() {
    let (store, log) = (Store::in_memory(), Log::default());
    let registry = registry(&store, &log);
    let cx = registry.cx();
    let mut app = EditorApp::new(cx, egui::Context::default());
    let welcome = &mut app.workbench_mut().documents_mut()[0];

    welcome.text = "one two".to_string();
    // Written through `DerefMut`: no event, so the count is stale.
    assert_eq!(plugin_wordcount::of(welcome).unwrap().words, 15);

    edited(welcome, cx, 0.0);
    assert_eq!(
        *plugin_wordcount::of(welcome).unwrap(),
        WordCount::of("one two")
    );
    assert!(plugin_autosave::of(welcome).unwrap().is_dirty());
}

#[test]
fn exit_closes_every_document_newest_first() {
    let (store, log) = (Store::in_memory(), Log::default());
    let registry = registry(&store, &log);
    let cx = registry.cx();
    let mut app = EditorApp::new(cx, egui::Context::default());
    app.workbench_mut().open(cx, "second", "");

    app.exit();

    let closed = [
        "second closing",
        "second dropped",
        "welcome.txt closing",
        "welcome.txt dropped",
    ];
    assert_eq!(log.take(), closed);
}

#[test]
fn dropping_the_app_without_exit_skips_the_closing_hooks() {
    let (store, log) = (Store::in_memory(), Log::default());
    let registry = registry(&store, &log);
    let cx = registry.cx();
    let mut app = EditorApp::new(cx, egui::Context::default());
    let welcome = &mut app.workbench_mut().documents_mut()[0];
    welcome.text.push_str("lost");
    edited(welcome, cx, 0.0);

    drop(app);

    // The state is dropped, but a child's `Drop` gets neither the document nor a `Cx`: the
    // autosave cannot save from there, and the edit is lost.
    assert_eq!(log.take(), ["welcome.txt dropped"]);
    assert_eq!(store.saves(), 0);
}
