//! rust-i18n-blog's messages (the same `locales/` directory) in a crate whose
//! build script registers that directory with cargo. `probe -- rebuild`
//! compares it with rust-i18n-blog, which goes stale when a locale file
//! changes because `i18n!` reads the files without telling cargo.
#![forbid(unsafe_code)]

use std::borrow::Cow;

use rust_i18n::t;

rust_i18n::i18n!("../blog/locales", fallback = "en");

pub fn read_more(locale: &str) -> Cow<'static, str> {
    t!("blog.read_more", locale = locale)
}

pub fn locales() -> Vec<Cow<'static, str>> {
    rust_i18n::available_locales!()
}
