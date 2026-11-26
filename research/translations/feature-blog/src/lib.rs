//! The "blog" feature: ships its messages for `en` and `de` as Fluent files,
//! embedded with `include_str!` so they travel inside this crate's rlib.
//!
//! The catalogue reaches the application two ways (check 3):
//!
//! * link time: a `linkme` registration into `catalogue::CATALOGUES`, which
//!   the app enumerates without naming this crate's items;
//! * explicitly: [`catalogue()`], which the app calls by name.
//!
//! Either way the blog does not decide its precedence; the app's layer list
//! does. `de` lacks `blog-empty` on purpose (check 2).
#![forbid(unsafe_code)]

use catalogue::{CATALOGUES, Catalogue, Ftl};
use linkme::distributed_slice;

pub const NAME: &str = "blog";

/// A `static`, so every user shares one copy of the embedded text.
pub static CATALOGUE: Catalogue = Catalogue {
    feature: NAME,
    files: &[
        Ftl {
            locale: "en",
            source: include_str!("../locales/en/blog.ftl"),
        },
        Ftl {
            locale: "de",
            source: include_str!("../locales/de/blog.ftl"),
        },
    ],
};

#[distributed_slice(CATALOGUES)]
static REGISTER: &Catalogue = &CATALOGUE;

/// Explicit registration: the app names this function in its layer list.
pub fn catalogue() -> &'static Catalogue {
    &CATALOGUE
}
