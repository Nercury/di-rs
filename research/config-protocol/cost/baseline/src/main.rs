//! Check 5 baseline: the cost probes' job with serde and toml only. Reads
//! `config/valid/app.toml` and `app.prod.toml`, deep-merges them by hand, applies
//! `APP_<SECTION>__<KEY>` env vars, deserializes, validates by hand and prints
//! the values every probe prints.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Root {
    mailer: Mailer,
    blog: Blog,
}

#[derive(Deserialize)]
#[serde(default)]
struct Mailer {
    dsn: String,
    from: String,
    reply_to: String,
    timeout_secs: u32,
    transports: Vec<String>,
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

#[derive(Deserialize)]
#[serde(default)]
struct Blog {
    title: String,
    posts_per_page: u32,
    allowed_tags: Vec<String>,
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

#[derive(Deserialize, Default)]
#[serde(default)]
struct Feed {
    path: String,
}

fn merge(base: &mut toml::Table, over: toml::Table) {
    for (key, value) in over {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(b)), toml::Value::Table(o)) => merge(b, o),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

fn insert(table: &mut toml::Table, path: &[String], value: toml::Value) {
    match path {
        [] => {}
        [key] => {
            table.insert(key.clone(), value);
        }
        [head, rest @ ..] => {
            let entry = table
                .entry(head.clone())
                .or_insert_with(|| toml::Value::Table(toml::Table::new()));
            if let toml::Value::Table(next) = entry {
                insert(next, rest, value);
            }
        }
    }
}

fn main() {
    // cost/measure changes this variable to make cargo rebuild this crate alone
    // (variables read with `option_env!` are tracked like source files).
    std::hint::black_box(option_env!("COST_EDIT_MARKER"));
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/valid");
    let mut table = toml::Table::new();
    for name in ["app.toml", "app.prod.toml"] {
        if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
            merge(&mut table, text.parse::<toml::Table>().expect("valid TOML"));
        }
    }
    for (key, value) in std::env::vars() {
        let Some(rest) = key.strip_prefix("APP_") else { continue };
        let path: Vec<String> = rest.split("__").map(str::to_lowercase).collect();
        let value = value
            .parse::<i64>()
            .map(toml::Value::Integer)
            .unwrap_or(toml::Value::String(value));
        insert(&mut table, &path, value);
    }
    let root = Root::deserialize(toml::Value::Table(table)).expect("config deserializes");
    let mut errors = Vec::new();
    if root.mailer.dsn.is_empty() {
        errors.push("mailer.dsn: empty");
    }
    if !(1..=300).contains(&root.mailer.timeout_secs) {
        errors.push("mailer.timeout_secs: out of range");
    }
    if root.mailer.transports.is_empty() {
        errors.push("mailer.transports: empty");
    }
    if root.blog.title.is_empty() || root.blog.title.len() > 80 {
        errors.push("blog.title: length");
    }
    if !(1..=100).contains(&root.blog.posts_per_page) {
        errors.push("blog.posts_per_page: out of range");
    }
    let _ = (&root.mailer.from, &root.mailer.reply_to, &root.mailer.headers, &root.blog.allowed_tags);
    let _ = root.blog.feeds.values().map(|f| f.path.len()).sum::<usize>();
    println!(
        "dsn={} timeout_secs={} title={} posts_per_page={} errors={}",
        root.mailer.dsn,
        root.mailer.timeout_secs,
        root.blog.title,
        root.blog.posts_per_page,
        errors.len()
    );
}
