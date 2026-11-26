//! The "related" feature: contributes related posts and a "popular" box to
//! `blog.post.sidebar`, and a stylesheet plus a script to `blog.post.head`.
//!
//! `related` has the same priority as the comments feature's `comments`, so
//! their relative order is decided by name alone; `related_css` and
//! `related_js` tie with `comments_css` the same way.
#![forbid(unsafe_code)]

use hooks_core::{Contribution, Feature, TemplateFile};
use linkme::distributed_slice;

pub const NAME: &str = "related";

pub static CONTRIBUTIONS: &[Contribution] = &[
    Contribution {
        feature: NAME,
        hook: "blog.post.sidebar",
        name: "related",
        priority: 100,
        template: "@related/sidebar.html",
    },
    Contribution {
        feature: NAME,
        hook: "blog.post.sidebar",
        name: "popular",
        priority: 50,
        template: "@related/popular.html",
    },
    Contribution {
        feature: NAME,
        hook: "blog.post.head",
        name: "related_css",
        priority: 0,
        template: "@related/head.html",
    },
    Contribution {
        feature: NAME,
        hook: "blog.post.head",
        name: "related_js",
        priority: 0,
        template: "@related/script.html",
    },
];

pub static TEMPLATES: &[TemplateFile] = &[
    TemplateFile {
        feature: NAME,
        name: "@related/sidebar.html",
        source: include_str!("../templates/sidebar.html"),
    },
    TemplateFile {
        feature: NAME,
        name: "@related/popular.html",
        source: include_str!("../templates/popular.html"),
    },
    TemplateFile {
        feature: NAME,
        name: "@related/head.html",
        source: include_str!("../templates/head.html"),
    },
    TemplateFile {
        feature: NAME,
        name: "@related/script.html",
        source: include_str!("../templates/script.html"),
    },
];

pub static FEATURE: Feature = Feature {
    name: NAME,
    hooks: &[],
    contributions: CONTRIBUTIONS,
    templates: TEMPLATES,
};

#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_RELATED: Contribution = CONTRIBUTIONS[0];
#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_POPULAR: Contribution = CONTRIBUTIONS[1];
#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_CSS: Contribution = CONTRIBUTIONS[2];
#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_JS: Contribution = CONTRIBUTIONS[3];

#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_SIDEBAR: TemplateFile = TEMPLATES[0];
#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_POPULAR: TemplateFile = TEMPLATES[1];
#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_HEAD: TemplateFile = TEMPLATES[2];
#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_SCRIPT: TemplateFile = TEMPLATES[3];
