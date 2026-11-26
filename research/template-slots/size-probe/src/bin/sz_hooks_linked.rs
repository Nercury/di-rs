//! hooks-core with the features registered through the linkme slices, the
//! app's edits applied, the blog page rendered through `hook()`.
#![forbid(unsafe_code)]

use std::sync::Arc;

use hooks_core::{Registry, Sources};

use feature_blog as _;
use feature_comments as _;
use feature_related as _;

fn main() {
    let sources = Sources::linked().app_templates(app_config::APP_TEMPLATES);
    let registry = Registry::build(&sources, &app_config::edits()).expect("valid registry");
    let env = hooks_core::jinja::environment(Arc::new(registry), None);
    let html = env
        .get_template("@blog/post.html")
        .and_then(|t| t.render(app_config::page_context()))
        .expect("renders");
    println!("{html}");
}
