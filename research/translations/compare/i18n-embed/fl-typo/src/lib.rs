//! Must not compile (check 4, `probe -- fail`): differs from `fl-control` only
//! in a misspelled message id and a misspelled argument name, which
//! i18n-embed-fl rejects at compile time.
#![forbid(unsafe_code)]

use std::sync::LazyLock;

use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed_fl::fl;

pub static LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| fluent_language_loader!());

pub fn texts() -> (String, String) {
    (
        fl!(LOADER, "blog-read-mor"),
        fl!(LOADER, "blog-published", autor = "Ana"),
    )
}
