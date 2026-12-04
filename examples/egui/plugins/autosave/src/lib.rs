//! A plugin that saves every document a while after its last edit, when it is closed, and when
//! File > Save all is chosen. The status bar shows whether the active document has unsaved
//! edits, or why its last save failed. View > Autosave after sets the delay.
//!
//! The plugin works at two levels. Each document gets an [`Autosave`] that knows whether that
//! document has unsaved edits. The workbench gets the two menu entries: Save all reaches the
//! `Autosave` of every open document through the workbench's documents, and the delay setting
//! is shared with the documents' hooks through [`Settings`], because a hook of a document cannot
//! read what the plugin attached to the workbench.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use di::Scope;
use editor_core::{Closing, Document, Edited, Menu, StatusItems, Tick, WorkbenchMenu};

/// Where documents are saved, keyed by title: in memory, and in a directory if one is given.
///
/// It is captured by the closures the plugin registers, and those are `Send + Sync`, so it is
/// shared through an `Arc` with a lock, although the editor uses it from one thread.
#[derive(Clone, Default)]
pub struct Store(Arc<Mutex<StoreInner>>);

#[derive(Default)]
struct StoreInner {
    saved: BTreeMap<String, String>,
    saves: u32,
    directory: Option<PathBuf>,
}

impl Store {
    /// A store that keeps what is saved in memory alone.
    pub fn in_memory() -> Store {
        Store::default()
    }

    /// A store that also writes every saved document to a file in `directory`.
    pub fn in_directory(directory: impl Into<PathBuf>) -> Store {
        let store = Store::default();
        store.inner().directory = Some(directory.into());
        store
    }

    /// The text last saved under `title`.
    pub fn get(&self, title: &str) -> Option<String> {
        self.inner().saved.get(title).cloned()
    }

    /// How many saves succeeded so far.
    pub fn saves(&self) -> u32 {
        self.inner().saves
    }

    fn save(&self, document: &Document) -> std::io::Result<()> {
        let mut inner = self.inner();
        if let Some(directory) = &inner.directory {
            let name: String = document
                .title
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '.' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            std::fs::create_dir_all(directory)?;
            std::fs::write(directory.join(name), &document.text)?;
        }
        inner.saves += 1;
        inner
            .saved
            .insert(document.title.clone(), document.text.clone());
        Ok(())
    }

    fn inner(&self) -> MutexGuard<'_, StoreInner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The delay between the last edit and the save, which View > Autosave after changes while the
/// editor runs. Shared by the workbench's menu hook, which writes it, and every document's
/// hooks, which read it.
#[derive(Clone)]
pub struct Settings(Arc<AtomicU64>);

impl Settings {
    pub fn new(delay: Duration) -> Settings {
        Settings(Arc::new(AtomicU64::new(delay.as_secs_f64().to_bits())))
    }

    pub fn delay(&self) -> Duration {
        Duration::from_secs_f64(self.seconds())
    }

    fn seconds(&self) -> f64 {
        f64::from_bits(self.0.load(Ordering::Relaxed))
    }

    fn set_seconds(&self, seconds: f64) {
        self.0.store(seconds.to_bits(), Ordering::Relaxed);
    }
}

/// The save state of one document.
#[derive(Debug, Default)]
pub struct Autosave {
    /// The time of the last edit that is not saved yet.
    dirty_since: Option<f64>,
    /// Why the last save failed; cleared by the next one that succeeds.
    error: Option<String>,
}

impl Autosave {
    pub fn is_dirty(&self) -> bool {
        self.dirty_since.is_some()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn flush(&mut self, store: &Store, document: &Document) {
        if self.dirty_since.is_none() {
            return;
        }
        match store.save(document) {
            Ok(()) => {
                self.dirty_since = None;
                self.error = None;
            }
            // Stays dirty, so that a later save tries again.
            Err(error) => self.error = Some(error.to_string()),
        }
    }
}

/// The save state of `document`, if this plugin is registered.
pub fn of(document: &Scope<Document>) -> Option<&Autosave> {
    Scope::child(document)
}

/// Saves documents to `store` once the delay in `settings` has passed since their last edit,
/// and when they are closed.
pub struct AutosavePlugin {
    pub store: Store,
    pub settings: Settings,
}

impl di::Plugin for AutosavePlugin {
    fn register(self, builder: &mut di::Builder) {
        let AutosavePlugin { store, settings } = self;
        let (on_tick, on_closing, on_menu) = (store.clone(), store.clone(), store);
        let (tick_settings, menu_settings) = (settings.clone(), settings);
        builder
            .attach(|_, _: &mut Document| Autosave::default())
            .on_mut::<Edited>(|_, _, autosave, edit| autosave.dirty_since = Some(edit.now))
            .on_mut::<Tick>(move |_, document, autosave, tick| {
                let Some(since) = autosave.dirty_since else {
                    return;
                };
                let due = since + tick_settings.seconds();
                if tick.now >= due {
                    autosave.flush(&on_tick, document);
                    if autosave.is_dirty() {
                        // The save failed: try again after another delay, not in every frame.
                        autosave.dirty_since = Some(tick.now);
                    }
                } else {
                    tick.egui
                        .request_repaint_after(Duration::from_secs_f64(due - tick.now));
                }
            })
            .on_mut::<Closing>(move |_, document, autosave, _| {
                autosave.flush(&on_closing, document)
            })
            .on::<StatusItems>(|_, _, autosave, status| {
                status.ui.separator();
                match (&autosave.error, autosave.is_dirty()) {
                    (Some(error), _) => status.ui.label(format!("save failed: {error}")),
                    (None, true) => status.ui.label("unsaved"),
                    (None, false) => status.ui.label("saved"),
                };
            });

        builder.on_mut::<WorkbenchMenu>(move |_, workbench, menu| match menu.menu {
            Menu::File => {
                if !menu.ui.button("Save all").clicked() {
                    return;
                }
                for document in workbench.documents_mut() {
                    let (document, mut children) = Scope::parts(document);
                    if let Some(autosave) = children.get_mut::<Autosave>() {
                        autosave.flush(&on_menu, document);
                    }
                }
            }
            Menu::View => {
                let mut seconds = menu_settings.seconds();
                let slider = egui::Slider::new(&mut seconds, 1.0..=9.0)
                    .text("Autosave after")
                    .suffix(" s");
                if menu.ui.add(slider).changed() {
                    menu_settings.set_seconds(seconds);
                }
            }
        });
    }
}
