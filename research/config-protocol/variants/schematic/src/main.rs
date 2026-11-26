//! The mailer, blog and newsletter sections modelled with schematic 0.21.3 and
//! run against the same fixtures as the figment kernel (`config/`), to see which
//! parts of the protocol schematic covers natively.
//!
//! Run: `cargo +stable run -p variant-schematic` (re-runs itself in a child
//! process with `APP_MAILER__DSN`, `APP_BLOG__POSTS_PER_PAGE` and the misspelled
//! `APP_MAILER__TIMEOUT_SEC` set, like the app's checks 1 and 3). PASS lines pin
//! observed schematic behaviour.
//!
//! Model: one root struct with a `#[setting(nested)]` field per feature; the
//! loader merges defaults < sources in the order added (prepends as in-memory
//! partials, then the files) < env vars, with per-field merge functions.

#![forbid(unsafe_code)]
// schematic passes a validator `&T` of the field type (`&String`, `&Vec<String>`).
#![allow(clippy::ptr_arg)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use schematic::schema::{SchemaField, SchemaGenerator, StructType, TomlTemplateRenderer};
use schematic::validate::{ValidateError, ValidateResult};
use schematic::{Config, ConfigLoader, Schema, SchemaBuilder, SchemaType};
use serde::{Deserialize, Serialize};

/// Mail delivery.
#[derive(Config, Debug)]
#[config(env_prefix = "APP_MAILER__")]
pub struct MailerConf {
    /// Transport DSN. Mail cannot be sent without one.
    #[setting(validate = schematic::validate::not_empty)]
    pub dsn: String,
    /// Sender address for messages that set none.
    #[setting(validate = email_or_empty)]
    pub from: String,
    /// Reply-To address added to every message.
    #[setting(validate = email_or_empty)]
    pub reply_to: String,
    /// Seconds to wait for the transport.
    #[setting(default = 10, validate = schematic::validate::in_range(1, 300))]
    pub timeout_secs: u32,
    /// Transports tried in order.
    #[setting(default = vec!["sendmail".to_string()], merge = schematic::merge::append_vec, validate = entries_not_empty)]
    pub transports: Vec<String>,
    /// Headers added to every message.
    #[setting(merge = schematic::merge::merge_btreemap)]
    pub headers: BTreeMap<String, String>,
}

/// The blog.
#[derive(Config, Debug)]
#[config(env_prefix = "APP_BLOG__")]
pub struct BlogConf {
    /// Title shown in the page header and in feeds.
    #[setting(default = "My blog", validate = schematic::validate::in_length(1, 80))]
    pub title: String,
    /// Posts per listing page.
    #[setting(default = 10, validate = schematic::validate::in_range(1, 100))]
    pub posts_per_page: u32,
    /// Tags authors may use.
    #[setting(default = vec!["news".to_string(), "release".to_string()])]
    pub allowed_tags: Vec<String>,
    /// Feeds by name.
    #[setting(default = default_feeds(), validate = feed_paths)]
    pub feeds: BTreeMap<String, Feed>,
    /// Comments under posts.
    #[setting(nested)]
    pub comments: CommentsConf,
}

/// One feed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schematic::Schematic)]
#[serde(deny_unknown_fields)]
pub struct Feed {
    /// URL path the feed is served at.
    pub path: String,
}

/// Comments under posts.
#[derive(Config, Debug)]
pub struct CommentsConf {
    /// Whether readers can comment.
    pub enabled: bool,
    /// Hold new comments until a moderator approves them.
    pub moderation: bool,
    /// Email the author about each new comment.
    pub notify_author: bool,
}

/// The newsletter.
#[derive(Config, Debug)]
pub struct NewsletterConf {
    /// List name shown in subscription emails.
    #[setting(default = "News", validate = schematic::validate::not_empty)]
    pub list_name: String,
    /// Days between digests.
    #[setting(default = 7, validate = schematic::validate::in_range(1, 31))]
    pub digest_days: u32,
}

/// The app's root: the feature list is a struct the app writes by hand.
#[derive(Config, Debug)]
pub struct AppConf {
    #[setting(nested)]
    pub mailer: MailerConf,
    #[setting(nested)]
    pub blog: BlogConf,
    #[setting(nested)]
    pub newsletter: NewsletterConf,
}

fn default_feeds() -> BTreeMap<String, Feed> {
    BTreeMap::from([("default".to_string(), Feed { path: "/feed.xml".to_string() })])
}

fn email_or_empty<D, C>(value: &String, _: &D, _: &C, _: bool) -> ValidateResult {
    let valid = match value.split_once('@') {
        _ if value.is_empty() => true,
        Some((local, domain)) => !local.is_empty() && domain.contains('.'),
        None => false,
    };
    if valid { Ok(()) } else { Err(ValidateError::new("not an email address")) }
}

fn entries_not_empty<D, C>(value: &Vec<String>, _: &D, _: &C, _: bool) -> ValidateResult {
    match value.iter().position(String::is_empty) {
        Some(i) => Err(ValidateError::new(format!("entry {i} is empty"))),
        None => Ok(()),
    }
}

fn feed_paths<D, C>(value: &BTreeMap<String, Feed>, _: &D, _: &C, _: bool) -> ValidateResult {
    match value.iter().find(|(_, f)| !f.path.starts_with('/')) {
        Some((name, _)) => Err(ValidateError::new(format!("feed `{name}` path must start with /"))),
        None => Ok(()),
    }
}

fn blog_prepend() -> PartialAppConf {
    PartialAppConf {
        mailer: Some(PartialMailerConf {
            from: Some("blog@example.com".into()),
            reply_to: Some("blog-replies@example.com".into()),
            transports: Some(vec!["blog-queue".into()]),
            headers: Some(BTreeMap::from([("X-Blog".into(), "1".into())])),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn newsletter_prepend() -> PartialAppConf {
    PartialAppConf {
        mailer: Some(PartialMailerConf {
            from: Some("news@example.com".into()),
            transports: Some(vec!["newsletter-queue".into()]),
            headers: Some(BTreeMap::from([
                ("X-Newsletter".into(), "1".into()),
                ("X-Blog".into(), "newsletter".into()),
            ])),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config").join(name)
}

fn load(dir: &str, profile: bool) -> Result<AppConf, schematic::ConfigError> {
    let mut loader = ConfigLoader::<AppConf>::new();
    // Later sources win; the first registered prepend (blog) is added last.
    loader.partial("prepend from newsletter", newsletter_prepend());
    loader.partial("prepend from blog", blog_prepend());
    loader.file(fixture(dir).join("app.toml"))?;
    if profile {
        loader.file_optional(fixture(dir).join("app.prod.toml"))?;
    }
    loader.set_root(fixture(""));
    Ok(loader.load()?.config)
}

#[derive(Default)]
struct Outcome {
    failed: bool,
}

impl Outcome {
    fn equal<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, actual: &T, expected: &T, why: &str) {
        let ok = actual == expected;
        self.failed |= !ok;
        if ok {
            println!("PASS schematic {what} = {actual:?}: {why}");
        } else {
            println!("FAIL schematic {what} = {actual:?}, expected {expected:?}: {why}");
        }
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// Full text of a schematic error, including miette's related errors.
fn describe(error: &schematic::ConfigError) -> String {
    use miette::Diagnostic;
    let mut text = error.to_string();
    if let Some(related) = error.related() {
        for r in related {
            text.push_str(&format!("\n    related: {r}"));
        }
    }
    let mut next = std::error::Error::source(error);
    while let Some(cause) = next {
        text.push_str(&format!("\n    caused by: {cause}"));
        next = cause.source();
    }
    text
}

fn run() -> bool {
    let mut out = Outcome::default();

    match load("valid", true) {
        Ok(conf) => {
            let m = &conf.mailer;
            out.equal("mailer.dsn", &m.dsn.as_str(), &"smtp://env-override:2525", "env is merged over every source");
            out.equal("mailer.from", &m.from.as_str(), &"blog@example.com", "the later partial (blog) wins");
            out.equal("mailer.reply_to", &m.reply_to.as_str(), &"app@example.com", "app file beats prepend");
            out.equal("mailer.timeout_secs", &m.timeout_secs, &5,
                "profile file beats app file; the misspelled APP_MAILER__TIMEOUT_SEC=1 is ignored without an error");
            out.equal("blog.posts_per_page", &conf.blog.posts_per_page, &25, "env name derived from env_prefix");
            out.equal("mailer.transports", &m.transports,
                &strings(&["sendmail", "newsletter-queue", "blog-queue", "smtp-main", "smtp-backup"]),
                "per-field merge = append_vec appends, but the default list is a layer too (Symfony drops it)");
            out.equal("mailer.headers", &m.headers.keys().cloned().collect::<Vec<_>>(),
                &strings(&["X-App", "X-Blog", "X-Env", "X-Newsletter"]),
                "per-field merge = merge_btreemap merges keys (shallow)");
            out.equal("mailer.headers[X-Blog]", &m.headers.get("X-Blog").cloned(), &Some("1".to_string()),
                "blog's partial is added after newsletter's, so it wins");
            out.equal("blog.feeds keys", &conf.blog.feeds.keys().cloned().collect::<Vec<_>>(), &strings(&["rss"]),
                "no merge function: the later map replaces the earlier one");
            out.equal("blog.allowed_tags", &conf.blog.allowed_tags, &strings(&["rust", "release"]), "list replaced");
        }
        Err(e) => {
            out.failed = true;
            println!("FAIL schematic valid fixture rejected: {}", describe(&e));
        }
    }

    // A prepend is an in-memory partial, validated like a file source.
    let typo = PartialAppConf {
        mailer: Some(PartialMailerConf {
            reply_to: Some("not-an-email".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut loader = ConfigLoader::<AppConf>::new();
    loader.partial("prepend from typo", typo);
    let loaded = loader
        .file(fixture("blog-only").join("app.toml"))
        .and_then(|loader| loader.load());
    match loaded {
        Ok(_) => {
            out.failed = true;
            println!("FAIL schematic accepted an invalid prepended partial");
        }
        Err(e) => {
            let text = describe(&e);
            println!("RESULT schematic invalid prepend: {text}");
            out.equal("invalid prepend rejected and named", &(text.contains("prepend from typo") && text.contains("not an email address")),
                &true, "ConfigLoader::partial sources go through the same per-source validation as files");
        }
    }

    match load("invalid", true) {
        Ok(_) => {
            out.failed = true;
            println!("FAIL schematic accepted the invalid fixture");
        }
        Err(e) => {
            let text = describe(&e);
            println!("RESULT schematic invalid fixture: {text}");
            let app_file_errors = ["dsn", "reply_to", "transports", "title", "digest_days"]
                .iter()
                .all(|k| text.contains(k));
            let later_errors = ["timeout_secs", "feeds", "posts_per_page"].iter().any(|k| text.contains(k));
            out.equal("invalid fixture: app.toml's 5 errors together, nothing from later layers",
                &(app_file_errors && !later_errors), &true,
                "each source is validated on its own and the first failing source stops the load (the kernel reports 9)");
        }
    }

    match load("unknown", false) {
        Ok(_) => {
            out.failed = true;
            println!("FAIL schematic accepted the unknown-keys fixture");
        }
        Err(e) => {
            let text = describe(&e);
            println!("RESULT schematic unknown fixture: {text}");
            let unknown = ["mailr", "transport", "sendr", "titel", "moderaton"];
            let reported = unknown.iter().filter(|k| text.contains(*k)).count();
            out.equal("unknown fixture: unknown keys named in the error", &reported, &1,
                "unknown fields are denied by default, first one only (the kernel reports every unknown section and key at once)");
        }
    }

    // The root type renders directly; a registry can also compose a root from
    // per-feature schemas at runtime, because schemas are plain values.
    let mut generator = SchemaGenerator::default();
    generator.add::<AppConf>();
    let template = generator.render(TomlTemplateRenderer::default()).expect("render");
    println!("----- TomlTemplateRenderer for AppConf -----\n{template}\n----- end -----");
    out.equal("root template has [blog.comments]", &template.contains("[blog.comments]"), &true,
        "nested configs render as full table paths");
    // A root whose fields are all nested tables renders its empty leaf set as a
    // first line `{}`, which TOML rejects; without that line the file parses.
    out.equal("root template parses as TOML", &toml::from_str::<toml::Table>(&template).is_ok(), &false,
        "the template starts with a bare `{}` line");
    let stripped = template.trim_start().trim_start_matches("{}");
    out.equal("root template without the leading `{}` parses as TOML",
        &toml::from_str::<toml::Table>(stripped).is_ok(), &true, "everything else is valid TOML");
    out.equal("template shows the transports default", &template.contains("transports = []"), &true,
        "only literal defaults reach the schema: `vec![\"sendmail\"]` renders as [] (feeds' function default as {})");

    let mut root = StructType::default();
    for (key, schema) in [
        ("mailer", SchemaBuilder::build_root::<MailerConf>()),
        ("blog", SchemaBuilder::build_root::<BlogConf>()),
    ] {
        root.fields.insert(key.to_string(), Box::new(SchemaField::new(schema)));
    }
    let mut composed = Schema::new(SchemaType::Struct(Box::new(root)));
    composed.name = Some("RegisteredFeatures".to_string());
    let mut generator = SchemaGenerator::default();
    generator.add_schema(&composed);
    let template = generator.render(TomlTemplateRenderer::default()).expect("render");
    println!("----- TomlTemplateRenderer for a root composed at runtime from [mailer, blog] -----\n{template}\n----- end -----");
    out.equal("runtime-composed template has [mailer], [blog.comments] and no [newsletter]",
        &(template.contains("[mailer]") && template.contains("[blog.comments]") && !template.contains("[newsletter]")),
        &true, "SchemaGenerator::add_schema renders the last added schema as the root");

    !out.failed
}

fn main() -> ExitCode {
    let ok = if std::env::args().nth(1).as_deref() == Some("run") {
        run()
    } else {
        let mut command = Command::new(std::env::current_exe().expect("path of this executable"));
        command.arg("run");
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().to_ascii_uppercase().starts_with("APP_") {
                command.env_remove(&name);
            }
        }
        command
            .env("APP_MAILER__DSN", "smtp://env-override:2525")
            .env("APP_BLOG__POSTS_PER_PAGE", "25")
            .env("APP_MAILER__TIMEOUT_SEC", "1");
        command.status().is_ok_and(|s| s.success())
    };
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
