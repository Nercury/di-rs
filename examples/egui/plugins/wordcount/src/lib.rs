//! A plugin that shows the number of words and characters of the active document in the status
//! bar. The count is kept per document and updated when the text changes, not counted again in
//! every frame.

#![forbid(unsafe_code)]

use di::Scope;
use editor_core::{Document, Edited, StatusItems};

/// The count of one document. It rides along with the document and dies with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordCount {
    pub words: usize,
    pub chars: usize,
}

impl WordCount {
    pub fn of(text: &str) -> WordCount {
        WordCount {
            words: text.split_whitespace().count(),
            chars: text.chars().count(),
        }
    }
}

/// The count of `document`, if this plugin is registered.
pub fn of(document: &Scope<Document>) -> Option<&WordCount> {
    Scope::child(document)
}

/// Keeps a word count per document and shows it in the status bar.
pub struct WordCountPlugin;

impl di::Plugin for WordCountPlugin {
    fn register(self, builder: &mut di::Builder) {
        builder
            .attach(|_, document: &mut Document| WordCount::of(&document.text))
            .on_mut::<Edited>(|_, document, count, _| *count = WordCount::of(&document.text))
            .on::<StatusItems>(|_, _, count, status| {
                status.ui.separator();
                status.ui.label(format!("{} words", count.words));
                status.ui.label(format!("{} chars", count.chars));
            });
    }
}
