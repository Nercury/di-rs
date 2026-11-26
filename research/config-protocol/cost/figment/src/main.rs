//! Check 5 figment probe: the cost probes' job with figment (toml, env), serde
//! and garde. With `--features reference` it also builds a schemars schema, as
//! the figment kernel does for its reference.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use figment::Figment;
use figment::providers::{Env, Format, Serialized, Toml};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Default, garde::Validate)]
#[cfg_attr(feature = "reference", derive(schemars::JsonSchema))]
#[serde(default)]
struct Root {
    #[garde(dive)]
    mailer: Mailer,
    #[garde(dive)]
    blog: Blog,
}

#[derive(Deserialize, Serialize, garde::Validate)]
#[cfg_attr(feature = "reference", derive(schemars::JsonSchema))]
#[serde(default)]
struct Mailer {
    #[garde(length(min = 1))]
    dsn: String,
    #[garde(skip)]
    from: String,
    #[garde(skip)]
    reply_to: String,
    #[garde(range(min = 1, max = 300))]
    timeout_secs: u32,
    #[garde(length(min = 1))]
    transports: Vec<String>,
    #[garde(skip)]
    headers: BTreeMap<String, String>,
}

impl Default for Mailer {
    fn default() -> Self {
        Mailer {
            dsn: String::new(),
            from: String::new(),
            reply_to: String::new(),
            timeout_secs: 10,
            transports: vec!["sendmail".to_string()],
            headers: BTreeMap::new(),
        }
    }
}

#[derive(Deserialize, Serialize, garde::Validate)]
#[cfg_attr(feature = "reference", derive(schemars::JsonSchema))]
#[serde(default)]
struct Blog {
    #[garde(length(min = 1, max = 80))]
    title: String,
    #[garde(range(min = 1, max = 100))]
    posts_per_page: u32,
    #[garde(skip)]
    allowed_tags: Vec<String>,
    #[garde(skip)]
    feeds: BTreeMap<String, Feed>,
}

impl Default for Blog {
    fn default() -> Self {
        Blog {
            title: "My blog".to_string(),
            posts_per_page: 10,
            allowed_tags: vec!["news".to_string(), "release".to_string()],
            feeds: BTreeMap::new(),
        }
    }
}

#[derive(Deserialize, Serialize, Default)]
#[cfg_attr(feature = "reference", derive(schemars::JsonSchema))]
#[serde(default)]
struct Feed {
    path: String,
}

fn main() {
    // cost/measure changes this variable to make cargo rebuild this crate alone
    // (variables read with `option_env!` are tracked like source files).
    std::hint::black_box(option_env!("COST_EDIT_MARKER"));
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/valid");
    let root: Root = Figment::from(Serialized::defaults(Root::default()))
        .merge(Toml::file_exact(dir.join("app.toml")))
        .merge(Toml::file_exact(dir.join("app.prod.toml")))
        .merge(Env::prefixed("APP_").split("__"))
        .extract()
        .expect("config deserializes");
    let errors = garde::Validate::validate(&root).err().map_or(0, |r| r.iter().count());
    #[cfg(feature = "reference")]
    println!("reference: {} bytes of JSON Schema", serde_json::to_string(&schemars::schema_for!(Root)).unwrap().len());
    println!(
        "dsn={} timeout_secs={} title={} posts_per_page={} errors={errors}",
        root.mailer.dsn, root.mailer.timeout_secs, root.blog.title, root.blog.posts_per_page
    );
}
