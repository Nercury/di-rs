//! The "comments" feature: contributes a comment list and a recent-comments
//! line to `blog.post.sidebar`, and its stylesheet to `blog.post.head`.
//!
//! It knows the blog's hooks only by name and does not depend on
//! feature-blog. Without the blog linked, its contributions are inactive
//! (listed by `Registry::inactive`), not an error.
#![forbid(unsafe_code)]

use hooks_core::{Contribution, Feature, TemplateFile};
use linkme::distributed_slice;

pub const NAME: &str = "comments";

pub static CONTRIBUTIONS: &[Contribution] = &[
    Contribution {
        feature: NAME,
        hook: "blog.post.sidebar",
        name: "comments",
        priority: 100,
        template: "@comments/sidebar.html",
    },
    Contribution {
        feature: NAME,
        hook: "blog.post.sidebar",
        name: "recent_comments",
        priority: 10,
        template: "@comments/recent.html",
    },
    Contribution {
        feature: NAME,
        hook: "blog.post.head",
        name: "comments_css",
        priority: 0,
        template: "@comments/head.html",
    },
];

pub static TEMPLATES: &[TemplateFile] = &[
    TemplateFile {
        feature: NAME,
        name: "@comments/sidebar.html",
        source: include_str!("../templates/sidebar.html"),
    },
    TemplateFile {
        feature: NAME,
        name: "@comments/recent.html",
        source: include_str!("../templates/recent.html"),
    },
    TemplateFile {
        feature: NAME,
        name: "@comments/head.html",
        source: include_str!("../templates/head.html"),
    },
];

pub static FEATURE: Feature = Feature {
    name: NAME,
    hooks: &[],
    contributions: CONTRIBUTIONS,
    templates: TEMPLATES,
};

#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_COMMENTS: Contribution = CONTRIBUTIONS[0];
#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_RECENT: Contribution = CONTRIBUTIONS[1];
#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_CSS: Contribution = CONTRIBUTIONS[2];

#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_SIDEBAR: TemplateFile = TEMPLATES[0];
#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_RECENT: TemplateFile = TEMPLATES[1];
#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_HEAD: TemplateFile = TEMPLATES[2];
