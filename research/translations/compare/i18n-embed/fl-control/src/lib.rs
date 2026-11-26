//! Control for `fl-typo` (check 4, `probe -- fail`): the same two `fl!` calls
//! with a message id and an argument name that exist in `en/blog.ftl`. Must
//! compile.
#![forbid(unsafe_code)]

use std::sync::LazyLock;

use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed_fl::fl;

pub static LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| fluent_language_loader!());

pub fn texts() -> (String, String) {
    (
        fl!(LOADER, "blog-read-more"),
        fl!(LOADER, "blog-published", author = "Ana"),
    )
}
