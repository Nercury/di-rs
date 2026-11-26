//! The theme feature built on rust-i18n (check 4): wants to override one blog
//! key, which rust-i18n supports through `rust_i18n::extend!`.
#![forbid(unsafe_code)]

rust_i18n::i18n!("locales");

/// Installs this crate's `rust_i18n_blog.*` keys in front of the blog's.
/// The blog accepts one extension per process; a second `extend!` panics.
pub fn install() {
    rust_i18n::extend!(rust_i18n_blog);
}
