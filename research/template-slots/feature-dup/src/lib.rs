//! A feature that registers a contribution named `comments` for
//! `blog.post.sidebar`, the name feature-comments already uses (check 3).
//!
//! Linked only into `app --bin dup_linked` (startup error from the linkme
//! slice) and `fixtures/dup-const-fail` (compile error from the const
//! assertion). Every other target leaves it unnamed, so it is not linked.
#![forbid(unsafe_code)]

use hooks_core::{Contribution, Feature, TemplateFile};
use linkme::distributed_slice;

pub const NAME: &str = "dup";

pub static CONTRIBUTIONS: &[Contribution] = &[Contribution {
    feature: NAME,
    hook: "blog.post.sidebar",
    name: "comments",
    priority: 5,
    template: "@dup/comments.html",
}];

pub static TEMPLATES: &[TemplateFile] = &[TemplateFile {
    feature: NAME,
    name: "@dup/comments.html",
    source: include_str!("../templates/comments.html"),
}];

pub static FEATURE: Feature = Feature {
    name: NAME,
    hooks: &[],
    contributions: CONTRIBUTIONS,
    templates: TEMPLATES,
};

#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_COMMENTS: Contribution = CONTRIBUTIONS[0];

#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_COMMENTS: TemplateFile = TEMPLATES[0];
