//! The blog feature built on rust-i18n 4.2.4 (check 4). `i18n!` parses
//! `locales/*.yml` inside the proc macro when this crate compiles and
//! generates this crate's private table, its `t!` plumbing, and a public
//! `_rust_i18n_extend` hook that `rust_i18n::extend!(rust_i18n_blog)` in
//! another crate calls to put that crate's `rust_i18n_blog.*` keys in front.
#![forbid(unsafe_code)]

use std::borrow::Cow;

use rust_i18n::t;

rust_i18n::i18n!("locales", fallback = "en");

/// The feature rendering its own text through its own `t!`.
pub fn read_more(locale: &str) -> Cow<'static, str> {
    t!("blog.read_more", locale = locale)
}

pub fn title(locale: &str, brand: &str) -> Cow<'static, str> {
    t!("blog.title", locale = locale, brand = brand)
}

pub fn comments(locale: &str, count: i64) -> Cow<'static, str> {
    t!("blog.comments", locale = locale, count = count)
}

pub fn empty(locale: &str) -> Cow<'static, str> {
    t!("blog.empty", locale = locale)
}

/// `t!` with the process-wide locale (`rust_i18n::set_locale`).
pub fn read_more_current() -> Cow<'static, str> {
    t!("blog.read_more")
}

/// An id that exists in no file: rust-i18n returns the key.
pub fn missing(locale: &str) -> Cow<'static, str> {
    t!("blog.nope", locale = locale)
}

/// The locales of the table `i18n!` generated (plus an extension's locales).
pub fn locales() -> Vec<Cow<'static, str>> {
    rust_i18n::available_locales!()
}
