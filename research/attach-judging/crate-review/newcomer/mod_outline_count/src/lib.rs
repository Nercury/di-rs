//! Newcomer test, a third crate: a mod of `Outline`, the parent that `mod_outline` nests in
//! every note. `mod_outline` does not know this crate.

use std::rc::Rc;

use mod_outline::{Describe, Outline, Rebuilt};

/// The child holds an `Rc`: children are not bounded.
pub struct Rebuilds {
    pub count: u32,
    tag: Rc<str>,
}

/// `tag` is plain data: the constructor captures a `String`, which is `Send + Sync`, and builds
/// the `Rc` per outline.
#[track_caller]
pub fn register(builder: &mut di::Builder, tag: &str) {
    let tag = tag.to_string();
    builder
        .attach(move |_, _: &mut Outline| Rebuilds {
            count: 0,
            tag: Rc::from(tag.as_str()),
        })
        .on_mut::<Rebuilt>(|_, _, rebuilds, _| rebuilds.count += 1)
        .on::<Describe>(|_, outline, rebuilds, lines| {
            lines.push(format!(
                "{}: {} headings, rebuilt {} times",
                rebuilds.tag,
                outline.headings.len(),
                rebuilds.count
            ));
        });
}
