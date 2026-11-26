//! The "blog" feature: owns the post page and the two hooks it renders,
//! `blog.post.head` (asset tags, the `libraries-extend` / `controllers.json`
//! case) and `blog.post.sidebar` (fragments), and contributes the first
//! fragment of each.
//!
//! `@blog/post.html` calls `{{ hook(...) }}`; `@blog/post_include.html` is the
//! same page written as a loop over `hook_items()` and `include`, so the app
//! can compare both extension points on identical data.
//!
//! Registration is offered both ways from one set of tables: [`FEATURE`] for
//! explicit registration, and one `linkme` entry per table row.
#![forbid(unsafe_code)]

use hooks_core::{Contribution, Feature, HookDecl, TemplateFile};
use linkme::distributed_slice;

pub const NAME: &str = "blog";
pub const HEAD: &str = "blog.post.head";
pub const SIDEBAR: &str = "blog.post.sidebar";

pub static HOOKS: &[HookDecl] = &[
    HookDecl {
        feature: NAME,
        name: HEAD,
    },
    HookDecl {
        feature: NAME,
        name: SIDEBAR,
    },
];

pub static CONTRIBUTIONS: &[Contribution] = &[
    Contribution {
        feature: NAME,
        hook: SIDEBAR,
        name: "author",
        priority: 300,
        template: "@blog/author.html",
    },
    Contribution {
        feature: NAME,
        hook: HEAD,
        name: "blog_css",
        priority: 100,
        template: "@blog/head.html",
    },
];

pub static TEMPLATES: &[TemplateFile] = &[
    TemplateFile {
        feature: NAME,
        name: "@blog/post.html",
        source: include_str!("../templates/post.html"),
    },
    TemplateFile {
        feature: NAME,
        name: "@blog/post_include.html",
        source: include_str!("../templates/post_include.html"),
    },
    TemplateFile {
        feature: NAME,
        name: "@blog/author.html",
        source: include_str!("../templates/author.html"),
    },
    TemplateFile {
        feature: NAME,
        name: "@blog/head.html",
        source: include_str!("../templates/head.html"),
    },
];

pub static FEATURE: Feature = Feature {
    name: NAME,
    hooks: HOOKS,
    contributions: CONTRIBUTIONS,
    templates: TEMPLATES,
};

#[distributed_slice(hooks_core::HOOKS)]
static REG_HOOK_HEAD: HookDecl = HOOKS[0];
#[distributed_slice(hooks_core::HOOKS)]
static REG_HOOK_SIDEBAR: HookDecl = HOOKS[1];

#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_AUTHOR: Contribution = CONTRIBUTIONS[0];
#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static REG_BLOG_CSS: Contribution = CONTRIBUTIONS[1];

#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_POST: TemplateFile = TEMPLATES[0];
#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_POST_INCLUDE: TemplateFile = TEMPLATES[1];
#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_AUTHOR: TemplateFile = TEMPLATES[2];
#[distributed_slice(hooks_core::TEMPLATES)]
static REG_T_HEAD: TemplateFile = TEMPLATES[3];
