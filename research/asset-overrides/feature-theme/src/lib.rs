//! The "theme" feature: extends the blog's post template by overriding one
//! block, and ships its own `static/theme.css`.
//!
//! Its `@blog/post.html` is registered under the *blog's* namespace (that is
//! what makes it an override) and starts with
//! `{% extends "@!blog/post.html" %}`, Twig's "original bundle template"
//! syntax, so it reuses the blog's markup and replaces only `title`.
//!
//! What a dependent crate cannot do to the blog's embedded resources (check 2)
//! is pinned down by a compile-fail doctest:
//!
//! The blog's rust-embed struct is closed: re-implementing `RustEmbed` for it
//! from another crate violates coherence.
//! ```compile_fail,E0117
//! impl rust_embed::RustEmbed for feature_blog::BlogTemplatesEmbed {
//!     fn get(_: &str) -> Option<rust_embed::EmbeddedFile> { None }
//!     fn iter() -> rust_embed::Filenames { unimplemented!() }
//! }
//! ```
//!
//! The same holds for include_dir: `feature_blog::TEMPLATES_DIR` is a plain
//! immutable `static`. Overriding is therefore always done by layering other
//! sources in front of the feature's (see `feature_blog::EmbedSource`).
#![forbid(unsafe_code)]

use asset_core::Asset;
use linkme::distributed_slice;

pub const NAME: &str = "theme";

/// The theme's template extends the blog's, a dependency rustc cannot see.
/// Naming the crate here makes it a used dependency, so linking the theme
/// always links the blog and its link-time asset registrations (an unnamed
/// dependency is not linked at all, and cargo flags it as unused).
pub use feature_blog as blog;

const POST_HTML: &[u8] = include_bytes!("../templates/blog/post.html");
const THEME_CSS: &[u8] = include_bytes!("../static/theme.css");

/// The theme's resources: an override in the blog's namespace and an asset
/// of its own.
///
/// Deliberately a `const` (feature-blog uses a `static`) to measure the
/// difference: the app names this const and the theme's own link-time
/// registration names it too, so each crate embeds its own copy of the bytes
/// and app.exe carries the theme's files twice.
pub const ASSETS: &[Asset] = &[
    Asset {
        feature: NAME,
        path: "@blog/post.html",
        bytes: POST_HTML,
    },
    Asset {
        feature: NAME,
        path: "@theme/theme.css",
        bytes: THEME_CSS,
    },
];

#[distributed_slice(asset_core::ASSETS)]
static REG_POST: Asset = ASSETS[0];
#[distributed_slice(asset_core::ASSETS)]
static REG_CSS: Asset = ASSETS[1];

/// What this crate's build script found in DEP_BLOG_TEMPLATES (empty if the
/// variable was absent). Direct dependent of a `links` package: present.
pub const BUILD_SAW_DEP_BLOG_TEMPLATES: &str = env!("THEME_BUILD_SAW_DEP_BLOG_TEMPLATES");
