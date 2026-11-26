//! Check 5 confique probe: the cost probes' job with confique (toml). With
//! `--features reference` it also renders confique's TOML template.

#![forbid(unsafe_code)]
// confique's derive passes its validate expressions `&T` of the field type.
#![allow(clippy::ptr_arg)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use confique::Config;
use serde::Deserialize;

#[derive(Config)]
struct Root {
    #[config(nested)]
    mailer: Mailer,
    #[config(nested)]
    blog: Blog,
}

#[derive(Config)]
struct Mailer {
    #[config(env = "APP_MAILER__DSN", validate(!dsn.is_empty(), "must not be empty"))]
    dsn: String,
    #[config(default = "")]
    from: String,
    #[config(default = "")]
    reply_to: String,
    #[config(default = 10, validate(*timeout_secs >= 1 && *timeout_secs <= 300, "must be in 1..=300"))]
    timeout_secs: u32,
    #[config(default = ["sendmail"], validate(!transports.is_empty(), "must not be empty"))]
    transports: Vec<String>,
    #[config(default = {})]
    headers: BTreeMap<String, String>,
}

#[derive(Config)]
struct Blog {
    #[config(default = "My blog", validate(!title.is_empty() && title.len() <= 80, "length must be 1..=80"))]
    title: String,
    #[config(default = 10, env = "APP_BLOG__POSTS_PER_PAGE", validate(*posts_per_page >= 1 && *posts_per_page <= 100, "must be in 1..=100"))]
    posts_per_page: u32,
    #[config(default = ["news", "release"])]
    allowed_tags: Vec<String>,
    #[config(default = {})]
    feeds: BTreeMap<String, Feed>,
}

#[derive(Deserialize)]
struct Feed {
    #[allow(dead_code)]
    path: String,
}

fn main() {
    // cost/measure changes this variable to make cargo rebuild this crate alone
    // (variables read with `option_env!` are tracked like source files).
    std::hint::black_box(option_env!("COST_EDIT_MARKER"));
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/valid");
    let root = Root::builder()
        .env()
        .file(dir.join("app.prod.toml"))
        .file(dir.join("app.toml"))
        .load()
        .expect("config loads");
    #[cfg(feature = "reference")]
    println!(
        "reference: {} bytes of TOML template",
        confique::toml::template::<Root>(confique::toml::FormatOptions::default()).len()
    );
    let _ = (&root.mailer.from, &root.mailer.reply_to, &root.mailer.transports, &root.mailer.headers);
    let _ = (&root.blog.allowed_tags, root.blog.feeds.len());
    // confique validates while loading, so a loaded config has no errors left.
    println!(
        "dsn={} timeout_secs={} title={} posts_per_page={} errors=0",
        root.mailer.dsn, root.mailer.timeout_secs, root.blog.title, root.blog.posts_per_page
    );
}
