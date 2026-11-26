//! Must-not-compile cases for askama (check 4). Every derive fails inside the
//! askama proc macro; `cargo +stable run -p probe-runner -- fail` builds this
//! crate and prints the compiler's messages.
//!
//! The common cause: askama resolves `extends`/`include` at compile time, by
//! file path, against directories relative to *this* crate's manifest dir.
//! Template names carry no crate or namespace, so another crate's template is
//! only reachable through a file path to that crate's sources.

use askama::Template;

// Uses feature-blog so the dependency is real; its BlogPost template exists,
// but that does not make the file "post.html" visible to this crate's derives.
pub use feature_blog::askama_templates::BlogPost;

/// A: the parent exists only in feature-blog; this crate's default search
/// path is `<this crate>/templates`.
#[derive(Template)]
#[template(
    source = r#"{% extends "post.html" %}{% block title %}[app] {{ title }}{% endblock %}"#,
    ext = "html"
)]
pub struct ExtendsForeignByName<'a> {
    pub title: &'a str,
    pub body: &'a str,
}

/// B: a Twig-style namespaced name is just a relative file path to askama.
#[derive(Template)]
#[template(
    source = r#"{% extends "@blog/post.html" %}{% block title %}[app] {{ title }}{% endblock %}"#,
    ext = "html"
)]
pub struct ExtendsForeignByNamespace<'a> {
    pub title: &'a str,
    pub body: &'a str,
}

/// C: an override that extends the original of the same name. With the
/// override first in `dirs`, "post.html" resolves (relative to the current
/// file first) to the override itself.
#[derive(Template)]
#[template(path = "post.html", config = "askama-self.toml")]
pub struct OverrideExtendsOriginal<'a> {
    pub title: &'a str,
    pub body: &'a str,
}

/// D: pulling the foreign file in with include_str!: the attribute value must
/// be a string literal, macros are not expanded inside it.
#[derive(Template)]
#[template(source = include_str!("../../feature-blog/askama/post.html"), ext = "html")]
pub struct IncludeStrSource<'a> {
    pub title: &'a str,
    pub body: &'a str,
}
