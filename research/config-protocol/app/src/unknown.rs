//! Check 3: misspelled sections and keys are errors, including a section for a
//! feature that exists but is not registered (Symfony: "There is no extension
//! able to load the configuration for ...") and a key a feature prepends.

use config_kernel::{Feature, Prepends, Registry, Sources};
use feature_blog::Blog;
use feature_mailer::Mailer;
use figment::Figment;
use figment::providers::{Format, Toml};
use serde::{Deserialize, Serialize};

use crate::outcome::{Outcome, config_root, fixture};

const C: u8 = 3;

/// A feature whose prepend misspells a mailer key.
struct Typo;

#[derive(Default, Serialize, Deserialize, garde::Validate, schemars::JsonSchema)]
struct TypoConfig {}

#[derive(Serialize)]
struct TypoPrepend {
    reply_too: &'static str,
}

impl Feature for Typo {
    const KEY: &'static str = "typo";
    type Config = TypoConfig;

    fn prepend(prepends: &mut Prepends) {
        prepends.section("mailer", TypoPrepend { reply_too: "typo@example.com" });
    }
}

/// The mailer section as plain serde with `deny_unknown_fields`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct StrictMailer {
    dsn: String,
    from: Option<String>,
    reply_to: Option<String>,
    timeout_secs: Option<u32>,
    transports: Option<Vec<String>>,
    headers: Option<std::collections::BTreeMap<String, String>>,
}

pub fn run(out: &mut Outcome) {
    // newsletter is deliberately not registered (fixture: config/unknown,
    // env APP_BLGO__TITLE=x and APP_MAILER__TIMEOUT_SEC=1). Env names map onto
    // config keys, so a misspelled variable is caught like a misspelled key.
    let registry = Registry::new().add::<Mailer>().add::<Blog>().add::<Typo>();
    let sources = Sources::app_files(fixture("unknown"), None)
        .env("APP_")
        .display_root(config_root());
    let expected = [
        ("blgo", "env APP_BLGO__TITLE", Some("did you mean `blog`?")),
        ("mailr", "unknown/app.toml", Some("did you mean `mailer`?")),
        ("newsletter", "unknown/app.toml", None),
        ("mailer.reply_too", "prepend from `typo`", Some("did you mean `reply_to`?")),
        ("mailer.timeout_sec", "env APP_MAILER__TIMEOUT_SEC", Some("did you mean `timeout_secs`?")),
        ("mailer.sendr", "unknown/app.toml", None),
        ("mailer.transport", "unknown/app.toml", Some("did you mean `transports`?")),
        ("blog.titel", "unknown/app.toml", Some("did you mean `title`?")),
        ("blog.comments.moderaton", "unknown/app.toml", Some("did you mean `moderation`?")),
    ];
    match registry.load(&sources) {
        Ok(_) => out.check(C, false, "the unknown-keys fixture was accepted"),
        Err(report) => {
            for error in &report.errors {
                out.result(C, format!("reported: {error}"));
            }
            for (path, origin, hint) in expected {
                let found = report.errors.iter().any(|e| {
                    e.path == path
                        && e.origin.as_deref() == Some(origin)
                        && hint.is_none_or(|h| e.message.contains(h))
                });
                let hint = hint.map(|h| format!(", \"{h}\"")).unwrap_or_default();
                out.check(C, found, format!("{path} rejected, origin {origin}{hint}"));
            }
            out.equal(C, "error count", &report.errors.len(), &expected.len(),
                "every unknown section and key in one report");
        }
    }

    // Plain serde stops at the first unknown field, in figment's sorted key order.
    let figment = Figment::from(Toml::file_exact(fixture("unknown").join("app.toml")))
        .merge(figment::providers::Serialized::default("mailer.reply_too", "typo@example.com"));
    match figment.extract_inner::<StrictMailer>("mailer") {
        Ok(_) => out.check(C, false, "deny_unknown_fields accepted the mailer section"),
        Err(error) => {
            out.result(C, format!("deny_unknown_fields: {error}"));
            out.equal(C, "deny_unknown_fields errors", &error.count(), &1,
                "serde reports only the first unknown key (`reply_too`) of three, so the kernel collects them with serde_ignored instead");
            out.equal(C, "figment extract_inner(\"mailer\") error path", &error.path,
                &vec!["reply_too".to_string(), "mailer".to_string()],
                "figment 0.10.19 appends the extracted key after the field path (reversed); the kernel uses focus + extract");
        }
    }
}
