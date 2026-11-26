//! Check 1: merge order and per-node merge rules.
//!
//! Precedence, lowest first: defaults < prepends (first registered feature
//! wins) < app file < profile file < env. Lists in `mailer.transports` append
//! (rule Append), `blog.allowed_tags` is replaced by a later list (no rule),
//! `mailer.headers` merges key by key (figment's map merge), `blog.feeds` is
//! replaced whole by the topmost source that sets it (rule Replace).

use std::collections::BTreeMap;

use config_kernel::{Layered, MergeMode, Registry, Sources};
use feature_blog::{Blog, BlogConfig};
use feature_mailer::{Mailer, MailerConfig};
use feature_newsletter::Newsletter;
use figment::Figment;
use figment::providers::Serialized;

use crate::outcome::{Outcome, config_root, fixture};

const C: u8 = 1;

fn sources() -> Sources {
    Sources::app_files(fixture("valid"), Some("prod"))
        .env("APP_")
        .display_root(config_root())
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// `[value <- origin, ...]` for a list, `{key: value <- origin, ...}` for a map.
fn with_origins(layered: &Layered, path: &str, keys: impl Iterator<Item = (String, String)>) -> String {
    keys.map(|(index_or_key, value)| {
        let sub = if index_or_key.starts_with('[') {
            format!("{path}{index_or_key}")
        } else {
            format!("{path}.{index_or_key}")
        };
        let origin = layered.origin(&sub).unwrap_or_else(|| "?".to_string());
        format!("{index_or_key} {value:?} <- {origin}")
    })
    .collect::<Vec<_>>()
    .join(", ")
}

pub fn run(out: &mut Outcome) {
    let registry = Registry::new().add::<Mailer>().add::<Blog>().add::<Newsletter>();
    let layered = match registry.layered(&sources(), MergeMode::NodeRules) {
        Ok(layered) => layered,
        Err(report) => {
            out.check(C, false, format!("layering failed:\n{report}"));
            return;
        }
    };
    out.result(C, format!("layers, lowest first: {}", layered.layers.join(" < ")));

    let loaded = match registry.load(&sources()) {
        Ok(loaded) => {
            out.check(C, true, "the valid fixture loads with mailer, blog, newsletter registered");
            loaded
        }
        Err(report) => {
            out.check(C, false, format!("the valid fixture was rejected:\n{report}"));
            return;
        }
    };
    let mailer = loaded.sections.get::<MailerConfig>().expect("mailer section");
    let blog = loaded.sections.get::<BlogConfig>().expect("blog section");
    let origin = |path: &str| layered.origin(path).unwrap_or_else(|| "?".to_string());

    let scalar = |out: &mut Outcome, path: &str, actual: String, expected: &str, why: &str| {
        let why = format!("{why} (set by {})", origin(path));
        out.equal(C, path, &actual, &expected.to_string(), &why);
    };
    scalar(out, "mailer.dsn", mailer.dsn.clone(), "smtp://env-override:2525", "env beats profile file, app file, defaults");
    scalar(out, "mailer.from", mailer.from.clone(), "blog@example.com", "prepend beats default; blog, registered before newsletter, wins");
    scalar(out, "mailer.reply_to", mailer.reply_to.clone(), "app@example.com", "app file beats prepend");
    scalar(out, "mailer.timeout_secs", mailer.timeout_secs.to_string(), "5", "profile file beats app file");
    scalar(out, "blog.title", blog.title.clone(), "Engineering blog", "app file beats default");
    scalar(out, "blog.posts_per_page", blog.posts_per_page.to_string(), "25", "env beats profile file; env text parsed as a number");

    // Symfony's order for a prototyped list: entries of the later-registered
    // prepend first (array_unshift), then the app file, then the profile file.
    out.equal(
        C,
        "mailer.transports",
        &mailer.transports,
        &strings(&["newsletter-queue", "blog-queue", "smtp-main", "smtp-backup"]),
        "rule Append: every source's entries, in Symfony's order; the default [\"sendmail\"] is dropped",
    );
    out.result(
        C,
        format!(
            "mailer.transports entries: {}",
            with_origins(&layered, "mailer.transports", mailer.transports.iter().enumerate().map(|(i, v)| (format!("[{i}]"), v.clone())))
        ),
    );
    out.equal(
        C,
        "blog.allowed_tags",
        &blog.allowed_tags,
        &strings(&["rust", "release"]),
        "no rule: the app file's list replaces the default list",
    );
    let headers: BTreeMap<String, String> = [("X-App", "demo"), ("X-Blog", "1"), ("X-Env", "prod"), ("X-Newsletter", "1")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    out.equal(
        C,
        "mailer.headers",
        &mailer.headers,
        &headers,
        "maps merge key by key across prepends, app and profile; X-Blog from blog beats newsletter's",
    );
    out.result(
        C,
        format!(
            "mailer.headers entries: {}",
            with_origins(&layered, "mailer.headers", mailer.headers.iter().map(|(k, v)| (k.clone(), v.clone())))
        ),
    );
    let feeds: Vec<&String> = blog.feeds.keys().collect();
    out.equal(
        C,
        "blog.feeds keys",
        &feeds,
        &vec![&"rss".to_string()],
        &format!(
            "rule Replace: the profile file's map replaces app.toml's `atom` and the default `default` (set by {})",
            origin("blog.feeds.rss")
        ),
    );

    naive(out, &registry);
    join_as_prepend(out);
    order_swapped(out);
    target_missing(out);
}

/// One figment strategy for every source, as a plain figment pipeline would do:
/// `merge`/`admerge` take the sources lowest precedence first, `join`/`adjoin`
/// highest first (they keep what is already there). Scalars come out right in
/// all four; lists and maps cannot.
fn naive(out: &mut Outcome, registry: &Registry) {
    let cases = [
        (
            MergeMode::Merge,
            "merge",
            strings(&["smtp-backup"]),
            strings(&["rust", "release"]),
            "the topmost list replaces the rest: prepended and app entries are lost (Append not expressible)",
        ),
        (
            MergeMode::Join,
            "join",
            strings(&["smtp-backup"]),
            strings(&["rust", "release"]),
            "the first list joined, the topmost, stays: the same loss as merge",
        ),
        (
            MergeMode::Admerge,
            "admerge",
            strings(&["sendmail", "newsletter-queue", "blog-queue", "smtp-main", "smtp-backup"]),
            strings(&["news", "release", "rust", "release"]),
            "every list is concatenated, the default [\"sendmail\"] included",
        ),
        (
            MergeMode::Adjoin,
            "adjoin",
            strings(&["smtp-backup", "smtp-main", "blog-queue", "newsletter-queue", "sendmail"]),
            strings(&["rust", "release", "news", "release"]),
            "every list is concatenated in falling precedence: admerge reversed",
        ),
    ];
    for (mode, name, transports_expected, tags_expected, why) in cases {
        let layered = registry.layered(&sources(), mode).expect("same sources as above");
        let f = &layered.figment;
        let from: String = f.extract_inner("mailer.from").unwrap_or_default();
        let transports: Vec<String> = f.extract_inner("mailer.transports").unwrap_or_default();
        let tags: Vec<String> = f.extract_inner("blog.allowed_tags").unwrap_or_default();
        let feeds: BTreeMap<String, figment::value::Value> = f.extract_inner("blog.feeds").unwrap_or_default();
        let feeds: Vec<String> = feeds.into_keys().collect();
        out.result(
            C,
            format!(
                "one `{name}` per source: mailer.from = {from:?}, mailer.transports = {transports:?}, \
                 blog.allowed_tags = {tags:?}, blog.feeds keys = {feeds:?}"
            ),
        );
        out.equal(C, &format!("{name}-only mailer.from"), &from, &"blog@example.com".to_string(),
            "scalars: precedence is right with the sources in the order this strategy needs");
        out.equal(C, &format!("{name}-only mailer.transports"), &transports, &transports_expected, why);
        let tags_why = if tags_expected.len() == 2 {
            "a list without a rule is replaced: right"
        } else {
            "a list meant to be replaced keeps the default entries (Replace for lists not expressible)"
        };
        out.equal(C, &format!("{name}-only blog.allowed_tags"), &tags, &tags_expected, tags_why);
        out.equal(C, &format!("{name}-only blog.feeds keys"), &feeds, &strings(&["atom", "default", "rss"]),
            "every figment strategy unions maps key by key; none replaces a map (Replace not expressible)");
    }
}

/// A figment `join` of a provider from another crate behaves like a prepend
/// only while no defaults layer sits in the figment before it: `join` keeps
/// whatever is already there, the defaults included.
fn join_as_prepend(out: &mut Outcome) {
    let defaults = Serialized::default("mailer", MailerConfig::default());
    let blog = Serialized::default("mailer.from", "blog@example.com");
    let newsletter = Serialized::default("mailer.from", "news@example.com");
    let after_defaults: String = Figment::new()
        .merge(&defaults)
        .join(&blog)
        .join(&newsletter)
        .extract_inner("mailer.from")
        .unwrap_or_default();
    let before_defaults: String = Figment::new()
        .join(&blog)
        .join(&newsletter)
        .join(&defaults)
        .extract_inner("mailer.from")
        .unwrap_or_default();
    out.equal(C, "join-as-prepend after a defaults layer: mailer.from", &after_defaults, &String::new(),
        "join keeps the default \"\", the prepend is lost");
    out.equal(C, "join-as-prepend before the defaults: mailer.from", &before_defaults, &"blog@example.com".to_string(),
        "prepends joined in registration order, then defaults joined: first registered wins");
}

/// Registering newsletter before blog flips every prepend conflict.
fn order_swapped(out: &mut Outcome) {
    let registry = Registry::new().add::<Mailer>().add::<Newsletter>().add::<Blog>();
    let loaded = match registry.load(&sources()) {
        Ok(loaded) => loaded,
        Err(report) => {
            out.check(C, false, format!("swapped order rejected:\n{report}"));
            return;
        }
    };
    let mailer = loaded.sections.get::<MailerConfig>().expect("mailer section");
    out.equal(C, "registered [mailer, newsletter, blog]: mailer.from", &mailer.from, &"news@example.com".to_string(),
        "the first registered prepend wins");
    out.equal(C, "registered [mailer, newsletter, blog]: mailer.transports", &mailer.transports,
        &strings(&["blog-queue", "newsletter-queue", "smtp-main", "smtp-backup"]),
        "the later-registered prepend's entries come first");
    out.equal(C, "registered [mailer, newsletter, blog]: mailer.headers[X-Blog]",
        &mailer.headers.get("X-Blog").cloned(), &Some("newsletter".to_string()), "newsletter now wins the shared key");
}

/// A prepend into a feature the app did not register is skipped, as Symfony's
/// merge pass ignores config for extensions that are not registered.
fn target_missing(out: &mut Outcome) {
    let registry = Registry::new().add::<Blog>();
    let sources = Sources::app_files(fixture("blog-only"), None).display_root(config_root());
    match registry.load(&sources) {
        Ok(loaded) => {
            let skipped = loaded.notes.iter().any(|n| n.contains("prepend from `blog` into `mailer` skipped"));
            out.check(C, skipped, format!("only blog registered: loads, prepend into mailer skipped ({})", loaded.notes.join("; ")));
        }
        Err(report) => out.check(C, false, format!("only blog registered: rejected:\n{report}")),
    }
}
