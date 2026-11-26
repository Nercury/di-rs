//! Check 5 schematic probe: the cost probes' job with schematic (config, env,
//! validate, toml). With `--features reference` it also renders schematic's
//! TOML template.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use schematic::{Config, ConfigLoader};
use serde::{Deserialize, Serialize};

#[derive(Config)]
struct Root {
    #[setting(nested)]
    mailer: Mailer,
    #[setting(nested)]
    blog: Blog,
}

#[derive(Config)]
#[config(env_prefix = "APP_MAILER__")]
struct Mailer {
    #[setting(validate = schematic::validate::not_empty)]
    dsn: String,
    from: String,
    reply_to: String,
    #[setting(default = 10, validate = schematic::validate::in_range(1, 300))]
    timeout_secs: u32,
    #[setting(default = vec!["sendmail".to_string()], validate = schematic::validate::not_empty)]
    transports: Vec<String>,
    headers: BTreeMap<String, String>,
}

#[derive(Config)]
#[config(env_prefix = "APP_BLOG__")]
struct Blog {
    #[setting(default = "My blog", validate = schematic::validate::in_length(1, 80))]
    title: String,
    #[setting(default = 10, validate = schematic::validate::in_range(1, 100))]
    posts_per_page: u32,
    #[setting(default = vec!["news".to_string(), "release".to_string()])]
    allowed_tags: Vec<String>,
    feeds: BTreeMap<String, Feed>,
}

/// Setting values must implement `Schematic`; its derive exists only with the
/// `schema` feature, and the trait's defaults suffice without it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "reference", derive(schematic::Schematic))]
struct Feed {
    path: String,
}

#[cfg(not(feature = "reference"))]
impl schematic::Schematic for Feed {}

fn main() {
    // cost/measure changes this variable to make cargo rebuild this crate alone
    // (variables read with `option_env!` are tracked like source files).
    std::hint::black_box(option_env!("COST_EDIT_MARKER"));
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/valid");
    let mut loader = ConfigLoader::<Root>::new();
    loader.file(dir.join("app.toml")).expect("source");
    loader.file_optional(dir.join("app.prod.toml")).expect("source");
    let root = loader.load().expect("config loads").config;
    #[cfg(feature = "reference")]
    {
        let mut generator = schematic::schema::SchemaGenerator::default();
        generator.add::<Root>();
        let template = generator
            .render(schematic::schema::TomlTemplateRenderer::default())
            .expect("render");
        println!("reference: {} bytes of TOML template", template.len());
    }
    let _ = (&root.mailer.from, &root.mailer.reply_to, &root.mailer.transports, &root.mailer.headers);
    let _ = (&root.blog.allowed_tags, root.blog.feeds.len());
    // schematic validates while loading, so a loaded config has no errors left.
    println!(
        "dsn={} timeout_secs={} title={} posts_per_page={} errors=0",
        root.mailer.dsn, root.mailer.timeout_secs, root.blog.title, root.blog.posts_per_page
    );
}
