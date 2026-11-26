//! The blog feature built on i18n-embed (check 4). Its messages are the same
//! `.ftl` files `feature-blog` ships (`<locale>/blog.ftl`, domain `blog`),
//! reached through a relative path.
//!
//! * [`Localizations`]: rust-embed over the locale directory. With
//!   `debug_assertions` on, rust-embed reads the files from disk at runtime;
//!   otherwise they are embedded.
//! * [`LOADER`]: the feature's `FluentLanguageLoader`. It sits behind an
//!   `ArcSwap`, so whoever holds `&LOADER` can reload it with other assets;
//!   that is the hook an app uses to put its overrides in front.
//! * `fl!` calls are checked at compile time against `en/blog.ftl`.
#![forbid(unsafe_code)]

use std::sync::LazyLock;

use i18n_embed::LanguageLoader;
use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed_fl::fl;
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../../feature-blog/locales/"]
pub struct Localizations;

pub static LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let loader: FluentLanguageLoader = fluent_language_loader!();
    loader
        .load_fallback_language(&Localizations)
        .expect("en/blog.ftl is present");
    loader.set_use_isolating(false);
    loader
});

/// The feature rendering its own text through its own loader.
pub fn read_more() -> String {
    fl!(LOADER, "blog-read-more")
}

pub fn title() -> String {
    fl!(LOADER, "blog-title")
}

pub fn comments(count: i64) -> String {
    fl!(LOADER, "blog-comments", count = count)
}
