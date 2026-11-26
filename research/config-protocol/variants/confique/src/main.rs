//! The mailer, blog and newsletter sections modelled with confique 0.5.0 and run
//! against the same fixtures as the figment kernel (`config/`), to see which
//! parts of the protocol confique covers natively.
//!
//! Run: `cargo +stable run -p variant-confique` (re-runs itself in a child
//! process with `APP_MAILER__DSN`, `APP_BLOG__POSTS_PER_PAGE` and the misspelled
//! `APP_MAILER__TIMEOUT_SEC` set, like the app's checks 1 and 3). PASS lines pin
//! observed confique behaviour.
//!
//! Model: one root struct with a `#[config(nested)]` field per feature, layers
//! loaded in priority order (earlier wins): env, profile file, app file, the
//! prepend layers in registration order, then `#[config(default)]` values. A
//! feature's prepend is a layer of the mailer's own type (`MailerConfLayer`);
//! only the app, which writes the root type, can place it in a root layer.

#![forbid(unsafe_code)]
// confique passes a field validator `&T` of the field type (`&String`, `&Vec<String>`),
// in the derive's generated code and in `email_or_empty`.
#![allow(clippy::ptr_arg)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use confique::toml::FormatOptions;
use confique::{Config, Layer};
use serde::Deserialize;

/// Mail delivery.
#[derive(Config, Debug)]
#[config(layer_attr(serde(deny_unknown_fields)))]
pub struct MailerConf {
    /// Transport DSN. Mail cannot be sent without one.
    #[config(env = "APP_MAILER__DSN", validate(!dsn.is_empty(), "must not be empty"))]
    pub dsn: String,
    /// Sender address for messages that set none.
    #[config(default = "", validate = email_or_empty)]
    pub from: String,
    /// Reply-To address added to every message.
    #[config(default = "", validate = email_or_empty)]
    pub reply_to: String,
    /// Seconds to wait for the transport.
    #[config(default = 10, validate(*timeout_secs >= 1 && *timeout_secs <= 300, "must be in 1..=300"))]
    pub timeout_secs: u32,
    /// Transports tried in order.
    #[config(default = ["sendmail"], validate(transports.iter().all(|t| !t.is_empty()), "entries must not be empty"))]
    pub transports: Vec<String>,
    /// Headers added to every message.
    #[config(default = {})]
    pub headers: BTreeMap<String, String>,
}

/// The blog.
#[derive(Config, Debug)]
#[config(layer_attr(serde(deny_unknown_fields)))]
pub struct BlogConf {
    /// Title shown in the page header and in feeds.
    #[config(default = "My blog", validate(!title.is_empty() && title.len() <= 80, "length must be 1..=80"))]
    pub title: String,
    /// Posts per listing page.
    #[config(default = 10, env = "APP_BLOG__POSTS_PER_PAGE", validate(*posts_per_page >= 1 && *posts_per_page <= 100, "must be in 1..=100"))]
    pub posts_per_page: u32,
    /// Tags authors may use.
    #[config(default = ["news", "release"])]
    pub allowed_tags: Vec<String>,
    /// Feeds by name.
    #[config(default = { "default": { "path": "/feed.xml" } }, validate(feeds.values().all(|f| f.path.starts_with('/')), "feed paths must start with /"))]
    pub feeds: BTreeMap<String, Feed>,
    /// Comments under posts.
    #[config(nested)]
    pub comments: CommentsConf,
}

/// One feed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feed {
    pub path: String,
}

/// Comments under posts.
#[derive(Config, Debug)]
#[config(layer_attr(serde(deny_unknown_fields)))]
pub struct CommentsConf {
    /// Whether readers can comment.
    #[config(default = false)]
    pub enabled: bool,
    /// Hold new comments until a moderator approves them.
    #[config(default = false)]
    pub moderation: bool,
    /// Email the author about each new comment.
    #[config(default = false)]
    pub notify_author: bool,
}

/// The newsletter.
#[derive(Config, Debug)]
#[config(layer_attr(serde(deny_unknown_fields)))]
pub struct NewsletterConf {
    /// List name shown in subscription emails.
    #[config(default = "News", validate(!list_name.is_empty(), "must not be empty"))]
    pub list_name: String,
    /// Days between digests.
    #[config(default = 7, validate(*digest_days >= 1 && *digest_days <= 31, "must be in 1..=31"))]
    pub digest_days: u32,
}

/// The app's root: the feature list is a struct the app writes by hand.
#[derive(Config, Debug)]
#[config(layer_attr(serde(deny_unknown_fields)))]
pub struct AppConf {
    #[config(nested)]
    pub mailer: MailerConf,
    #[config(nested)]
    pub blog: BlogConf,
    #[config(nested)]
    pub newsletter: NewsletterConf,
}

fn email_or_empty(value: &String) -> Result<(), &'static str> {
    let valid = match value.split_once('@') {
        _ if value.is_empty() => true,
        Some((local, domain)) => !local.is_empty() && domain.contains('.'),
        None => false,
    };
    if valid { Ok(()) } else { Err("not an email address") }
}

/// The blog's prepend into the mailer. `layer!` deserializes every value like a
/// file value, so the mailer's field validators run on it.
fn blog_prepend() -> Result<MailerConfLayer, confique::Error> {
    confique::layer!(MailerConf {
        from: "blog@example.com",
        reply_to: "blog-replies@example.com",
        transports: ["blog-queue"],
        headers: { "X-Blog": "1" },
    })
}

fn newsletter_prepend() -> Result<MailerConfLayer, confique::Error> {
    confique::layer!(MailerConf {
        from: "news@example.com",
        transports: ["newsletter-queue"],
        headers: { "X-Newsletter": "1", "X-Blog": "newsletter" },
    })
}

/// A mailer layer placed in the root layer, which only the app can write.
fn in_root(mailer: MailerConfLayer) -> AppConfLayer {
    AppConfLayer {
        mailer,
        ..AppConfLayer::empty()
    }
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config").join(name)
}

/// Loads a fixture with the given prepends, first registered first.
fn load_with(dir: &str, profile: bool, prepends: Vec<MailerConfLayer>) -> Result<AppConf, confique::Error> {
    let mut builder = AppConf::builder().env();
    if profile {
        builder = builder.file(fixture(dir).join("app.prod.toml"));
    }
    builder = builder.file(fixture(dir).join("app.toml"));
    for prepend in prepends {
        builder = builder.layer(in_root(prepend));
    }
    builder.load()
}

fn load(dir: &str, profile: bool) -> Result<AppConf, confique::Error> {
    let prepends = vec![
        blog_prepend().expect("the blog's prepend is valid"),
        newsletter_prepend().expect("the newsletter's prepend is valid"),
    ];
    load_with(dir, profile, prepends)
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
            println!("PASS confique {what} = {actual:?}: {why}");
        } else {
            println!("FAIL confique {what} = {actual:?}, expected {expected:?}: {why}");
        }
    }
}

/// confique's `Display` names only the failing source; the field and rule are
/// in the `source()` chain.
fn chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut next = error.source();
    while let Some(cause) = next {
        text.push_str(&format!(" | caused by: {cause}"));
        next = cause.source();
    }
    text
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn run() -> bool {
    let mut out = Outcome::default();

    // Check 1: precedence and merge rules.
    match load("valid", true) {
        Ok(conf) => {
            let m = &conf.mailer;
            out.equal("mailer.dsn", &m.dsn.as_str(), &"smtp://env-override:2525", "env layer first, so it wins");
            out.equal("mailer.from", &m.from.as_str(), &"blog@example.com", "the earlier prepend layer (blog) wins");
            out.equal("mailer.reply_to", &m.reply_to.as_str(), &"app@example.com", "app file beats prepend");
            out.equal("mailer.timeout_secs", &m.timeout_secs, &5,
                "profile file beats app file; the misspelled APP_MAILER__TIMEOUT_SEC=1 is ignored without an error");
            out.equal("blog.posts_per_page", &conf.blog.posts_per_page, &25, "per-field env var, named by hand");
            out.equal("mailer.transports", &m.transports, &strings(&["smtp-backup"]),
                "a list is one leaf: the highest layer replaces it, no append (Symfony: 4 entries)");
            out.equal("mailer.headers keys", &m.headers.keys().cloned().collect::<Vec<_>>(), &strings(&["X-Env"]),
                "a map is one leaf too: no key-by-key merge (Symfony: X-App, X-Blog, X-Env, X-Newsletter)");
            out.equal("blog.feeds keys", &conf.blog.feeds.keys().cloned().collect::<Vec<_>>(), &strings(&["rss"]),
                "replace is the only map behaviour, which happens to be what `feeds` wants");
            out.equal("blog.allowed_tags", &conf.blog.allowed_tags, &strings(&["rust", "release"]), "list replaced");
        }
        Err(e) => {
            out.failed = true;
            println!("FAIL confique valid fixture rejected: {}", chain(&e));
        }
    }

    // Prepends and field validators: `layer!` runs them, a layer built as a
    // struct literal and passed to `Builder::layer` skips them.
    let checked = confique::layer!(MailerConf { reply_to: "not-an-email" });
    out.equal("layer!(MailerConf { reply_to: \"not-an-email\" }) is an error", &checked.is_err(), &true,
        "layer! applies the field's validator to a prepended value");
    let literal = || MailerConfLayer {
        reply_to: Some("not-an-email".to_string()),
        ..MailerConfLayer::empty()
    };
    match load_with("blog-only", false, vec![literal()]) {
        Ok(conf) => out.equal("struct-literal prepend: loaded mailer.reply_to", &conf.mailer.reply_to.as_str(),
            &"not-an-email", "Builder::layer runs no field validator, so the invalid value is booted with"),
        Err(e) => {
            out.failed = true;
            println!("FAIL confique struct-literal prepend rejected: {}", chain(&e));
        }
    }
    out.equal("Layer::validate() on the struct-literal prepend is an error", &literal().validate().is_err(), &true,
        "the app has to call it for every layer it did not load from a file or env");

    // Check 2: errors are not aggregated; the first failing layer or field stops the load.
    match load("invalid", true) {
        Ok(_) => {
            out.failed = true;
            println!("FAIL confique accepted the invalid fixture");
        }
        Err(e) => {
            let text = chain(&e);
            println!("RESULT confique invalid fixture: {text}");
            // Sources load in priority order (app.prod.toml before app.toml) and
            // toml visits keys sorted (blog before mailer), so the feeds rule fails
            // first and the load stops.
            let first_only = text.contains("validation failed for 'feeds'")
                && !text.contains("timeout_secs")
                && !text.contains("dsn");
            out.equal("invalid fixture reports only blog.feeds", &first_only, &true,
                "one error per load: field validators run while a layer deserializes (the kernel reports 9)");
        }
    }

    // Check 3: unknown keys and sections via serde's deny_unknown_fields on the layers.
    match load("unknown", false) {
        Ok(_) => {
            out.failed = true;
            println!("FAIL confique accepted the unknown-keys fixture");
        }
        Err(e) => {
            let text = chain(&e);
            println!("RESULT confique unknown fixture: {text}");
            let first_only = text.contains("unknown field `moderaton`") && !text.contains("mailr");
            out.equal("unknown fixture reports only blog.comments.moderaton", &first_only, &true,
                "deny_unknown_fields stops at the first unknown key in sorted order, with a line/column \
                 snippet; `[newsletter]` is accepted because the hand-written root lists it (the kernel reports every unknown section and key at once)");
        }
    }

    // Check 4: templates come from a type's static META, so the combined
    // reference needs the hand-written root type; a per-feature template has
    // no section prefix.
    let template = confique::toml::template::<AppConf>(FormatOptions::default());
    println!("----- confique::toml::template::<AppConf> -----\n{template}----- end -----");
    out.equal("root template has [blog.comments]", &template.contains("[blog.comments]"), &true,
        "nested tables get full paths when rendered from the root");
    out.equal("root template marks the required dsn", &template.contains("Required!"), &true,
        "a field without default is flagged");
    let blog_only = confique::toml::template::<BlogConf>(FormatOptions::default());
    out.equal("per-feature template uses [comments]", &(blog_only.contains("[comments]") && !blog_only.contains("[blog")), &true,
        "a feature's own template lacks its root key, so concatenating them is not a valid file");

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
