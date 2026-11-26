//! hooks-core with the features registered explicitly, the app's edits
//! applied, the blog page rendered through `hook()`. The features' linkme
//! entries are still linked: naming a feature crate pulls in its object code,
//! and with it the `#[used]` slice elements (all 22 `REG_*` statics appear in
//! this binary's link map).
#![forbid(unsafe_code)]

use std::sync::Arc;

use hooks_core::{Registry, Sources};

fn main() {
    let sources = Sources::new()
        .feature(&feature_blog::FEATURE)
        .feature(&feature_comments::FEATURE)
        .feature(&feature_related::FEATURE)
        .app_templates(app_config::APP_TEMPLATES);
    let registry = Registry::build(&sources, &app_config::edits()).expect("valid registry");
    let env = hooks_core::jinja::environment(Arc::new(registry), None);
    let html = env
        .get_template("@blog/post.html")
        .and_then(|t| t.render(app_config::page_context()))
        .expect("renders");
    println!("{html}");
}
