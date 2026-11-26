//! The "blog" feature: ships `templates/post.html`, `templates/_byline.html`
//! and `static/blog.css`, exposed through every mechanism under test so the
//! app can compare them on the same files:
//!
//! * [`ASSETS`]: an array built with `include_bytes!` (check 1), held in a
//!   `static` so every user shares one copy of the bytes.
//! * link-time registration of the same array into [`asset_core::ASSETS`]
//!   (check 3).
//! * [`BlogTemplatesEmbed`] (rust-embed) and [`TEMPLATES_DIR`] (include_dir)
//!   (check 2).
//! * with the `askama` feature, [`askama_templates::BlogPost`], a template
//!   compiled inside this crate (check 4).
//! * build.rs metadata: `DEP_BLOG_TEMPLATES`/`STATIC`/`ASKAMA` (check 5).
#![forbid(unsafe_code)]

use std::borrow::Cow;

use asset_core::{Asset, AssetSource};
use linkme::distributed_slice;

pub const NAME: &str = "blog";

const POST_HTML: &[u8] = include_bytes!("../templates/post.html");
const BYLINE_HTML: &[u8] = include_bytes!("../templates/_byline.html");
const BLOG_CSS: &[u8] = include_bytes!("../static/blog.css");

/// The feature's resources, embedded at compile time.
///
/// A `static`, not a `const`: a `const` is instantiated in every crate that
/// names it, and each instantiation carries its own copy of the bytes
/// (measured in app.exe: one copy of each blog file, two of the theme's,
/// whose table is a `const`).
pub static ASSETS: &[Asset] = &[
    Asset {
        feature: NAME,
        path: "@blog/post.html",
        bytes: POST_HTML,
    },
    Asset {
        feature: NAME,
        path: "@blog/_byline.html",
        bytes: BYLINE_HTML,
    },
    Asset {
        feature: NAME,
        path: "@blog/blog.css",
        bytes: BLOG_CSS,
    },
];

// The same three assets registered at link time. The app never names these
// statics; they reach `asset_core::ASSETS` through the linker.
#[distributed_slice(asset_core::ASSETS)]
static REG_POST: Asset = ASSETS[0];
#[distributed_slice(asset_core::ASSETS)]
static REG_BYLINE: Asset = ASSETS[1];
#[distributed_slice(asset_core::ASSETS)]
static REG_CSS: Asset = ASSETS[2];

/// rust-embed over `templates/`. With `debug_assertions` on (dev profile)
/// `get` reads the file from this crate's source dir at runtime; otherwise
/// the derive emits `include_bytes!` for every file found at compile time.
/// The switch must agree between rust-embed and every crate deriving
/// `RustEmbed` in the build, so it cannot be flipped for one feature
/// (`probe-runner -- modes`); rust-embed's `debug-embed` cargo feature flips
/// it for all of them.
#[derive(rust_embed::RustEmbed)]
#[folder = "templates/"]
#[prefix = "@blog/"]
pub struct BlogTemplatesEmbed;

/// include_dir over `templates/`: always embedded, in every profile.
pub static TEMPLATES_DIR: include_dir::Dir<'static> =
    include_dir::include_dir!("$CARGO_MANIFEST_DIR/templates");

/// rust-embed as a resolver layer: the feature's embed struct is closed (its
/// folder is fixed when this crate compiles), so overriding happens by
/// putting other layers in front of it.
pub struct EmbedSource;

impl AssetSource for EmbedSource {
    fn get(&self, path: &str) -> Option<Cow<'static, [u8]>> {
        BlogTemplatesEmbed::get(path).map(|f| f.data)
    }

    fn paths(&self) -> Vec<String> {
        BlogTemplatesEmbed::iter().map(Cow::into_owned).collect()
    }
}

/// include_dir as a resolver layer, mounted at `@blog/`.
pub struct DirEmbedSource;

impl AssetSource for DirEmbedSource {
    fn get(&self, path: &str) -> Option<Cow<'static, [u8]>> {
        let rel = path.strip_prefix("@blog/")?;
        TEMPLATES_DIR
            .get_file(rel)
            .map(|f| Cow::Borrowed(f.contents()))
    }

    fn paths(&self) -> Vec<String> {
        TEMPLATES_DIR
            .files()
            .map(|f| format!("@blog/{}", f.path().display()))
            .collect()
    }
}

/// Compile-time templates (askama). The template source is located through
/// this crate's `askama.toml` (`dirs = ["askama"]`) when this crate compiles,
/// and the rendering code is generated here; nothing a dependent does can
/// change what `BlogPost` renders.
#[cfg(feature = "askama")]
pub mod askama_templates {
    #[derive(askama::Template)]
    #[template(path = "post.html")]
    pub struct BlogPost<'a> {
        pub title: &'a str,
        pub body: &'a str,
    }
}
