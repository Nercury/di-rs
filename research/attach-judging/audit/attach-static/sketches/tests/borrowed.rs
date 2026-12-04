//! Nothing in the static design is keyed by `TypeId`, so nothing has to be `'static`: a parent
//! may borrow, and a mod and its children may borrow data that outlives the registry, where a
//! runtime registry needs `Rc`. This works with `di` as it is.

use std::cell::RefCell;

use di::{Create, Mod, Registry};

/// A parent that borrows its text.
struct Document<'a> {
    text: &'a str,
    words: usize,
}

/// Patch-only mod of every `Document<'a>`.
struct CountWords;

impl<'a, C> Mod<Document<'a>, C> for CountWords {
    type Child = ();

    fn attach(&self, document: &mut Document<'a>, _cx: &C) {
        document.words = document.text.split_whitespace().count();
    }
}

/// A mod that borrows its sink instead of sharing it through `Rc`.
struct Journal<'s> {
    sink: &'s RefCell<Vec<String>>,
}

/// Its child borrows the same sink and writes to it when the document dies.
struct Entry<'s> {
    sink: &'s RefCell<Vec<String>>,
    words: usize,
}

impl<'a, 's, C> Mod<Document<'a>, C> for Journal<'s> {
    type Child = Entry<'s>;

    fn attach(&self, document: &mut Document<'a>, _cx: &C) -> Entry<'s> {
        Entry { sink: self.sink, words: document.words }
    }
}

impl Drop for Entry<'_> {
    fn drop(&mut self) {
        self.sink.borrow_mut().push(format!("closed a document of {} words", self.words));
    }
}

#[test]
fn parents_mods_and_children_may_borrow() {
    let sink = RefCell::new(Vec::new());
    let registry = Registry::new()
        .with(di::parent::<Document<'_>>())
        .with(di::attach::<Document<'_>, _>(CountWords))
        .with(di::attach::<Document<'_>, _>(Journal { sink: &sink }));

    let text = String::from("riding along with the parent");
    let document = registry.create(Document { text: &text, words: 0 });
    assert_eq!(document.words, 5);
    drop(document);

    // A second document with a shorter-lived text, from the same registry.
    {
        let short_lived = String::from("two words");
        let document = registry.create(Document { text: &short_lived, words: 0 });
        assert_eq!(document.words, 2);
    }

    assert_eq!(*sink.borrow(), ["closed a document of 5 words", "closed a document of 2 words"]);
}
