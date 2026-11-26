//! The blog feature built on fluent-templates (check 4). Its messages are the
//! same `.ftl` files `feature-blog` ships, reached through a relative path so
//! every library under comparison formats identical text.
//!
//! `static_loader!` lists the locale directory when this crate compiles,
//! emits one `include_str!` per file, and builds the bundles on first use
//! (`LazyLock`). The feature formats its own text through its own static, the
//! way feature code normally does.
#![forbid(unsafe_code)]

use fluent_templates::{LanguageIdentifier, Loader, static_loader};

static_loader! {
    pub static LOCALES = {
        locales: "../../../feature-blog/locales",
        fallback_language: "en",
        // Plain strings for comparison; the default wraps placeables in
        // Unicode isolation marks.
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

/// The feature rendering its own "read more" link text.
pub fn read_more(lang: &LanguageIdentifier) -> String {
    LOCALES.lookup(lang, "blog-read-more")
}
