//! The "theme" feature: overrides some blog messages (a term and one message)
//! and adds messages of its own, for `en` and `de`.
//!
//! It registers exactly like the blog (link-time slice entry plus an explicit
//! [`catalogue()`] function) and does not depend on the blog crate: Fluent ids
//! are global within a bundle, so an override is just a definition with the
//! same id in a higher layer. Whether it overrides is the app's decision.
#![forbid(unsafe_code)]

use catalogue::{CATALOGUES, Catalogue, Ftl};
use linkme::distributed_slice;

pub const NAME: &str = "theme";

pub static CATALOGUE: Catalogue = Catalogue {
    feature: NAME,
    files: &[
        Ftl {
            locale: "en",
            source: include_str!("../locales/en/theme.ftl"),
        },
        Ftl {
            locale: "de",
            source: include_str!("../locales/de/theme.ftl"),
        },
    ],
};

#[distributed_slice(CATALOGUES)]
static REGISTER: &Catalogue = &CATALOGUE;

pub fn catalogue() -> &'static Catalogue {
    &CATALOGUE
}
