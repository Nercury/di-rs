//! The application's hook configuration: its own templates, its edits to the
//! features' contributions, and the page context. Shared by `app` and
//! `size-probe`, so both render the same page.
//!
//! Names no feature crate: each binary decides which features it links.
#![forbid(unsafe_code)]

use hooks_core::{Contribution, Edits, TemplateFile};
use minijinja::{Value, context};

pub const SIDEBAR: &str = "blog.post.sidebar";
pub const HEAD: &str = "blog.post.head";

pub static APP_TEMPLATES: &[TemplateFile] = &[
    TemplateFile {
        feature: "app",
        name: "@app/comments_compact.html",
        source: include_str!("../templates/comments_compact.html"),
    },
    TemplateFile {
        feature: "app",
        name: "@app/newsletter.html",
        source: include_str!("../templates/newsletter.html"),
    },
];

/// The app's changes, by contribution name: disable `popular` (a sidebar
/// fragment) and `related_js` (a head asset, the `controllers.json`
/// `enabled: false` case), replace `comments` with a compact template that
/// keeps its priority, and add `newsletter`.
pub fn edits() -> Edits {
    Edits::new()
        .disable(SIDEBAR, "popular")
        .disable(HEAD, "related_js")
        .replace(SIDEBAR, "comments", "@app/comments_compact.html")
        .add(Contribution {
            feature: "app",
            hook: SIDEBAR,
            name: "newsletter",
            priority: 200,
            template: "@app/newsletter.html",
        })
}

/// The page context. The title and one comment carry markup that must come
/// out escaped.
pub fn page_context() -> Value {
    context! {
        post => context! {
            title => "Hello <World>",
            author => "Ann",
            body => "Body text",
            comments => vec![
                context! { author => "Bob", text => "<script>alert(1)</script>" },
                context! { author => "Cy", text => "Nice & short" },
            ],
            related => vec!["First post", "Second post"],
        }
    }
}
