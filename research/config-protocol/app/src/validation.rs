//! Check 2: every section is validated before boot and all errors come back in
//! one report, each with its key path and the source that set the value.

use config_kernel::{Registry, Sources};
use feature_blog::Blog;
use feature_mailer::Mailer;
use feature_newsletter::Newsletter;

use crate::outcome::{Outcome, config_root, fixture};

const C: u8 = 2;

pub fn run(out: &mut Outcome) {
    let registry = Registry::new().add::<Mailer>().add::<Blog>().add::<Newsletter>();

    // Nine broken values across three sections, three sources and one
    // cross-section rule (fixture: config/invalid, env APP_BLOG__POSTS_PER_PAGE=500).
    let sources = Sources::app_files(fixture("invalid"), Some("prod"))
        .env("APP_")
        .display_root(config_root());
    let expected = [
        ("mailer.dsn", "invalid/app.toml"),
        ("mailer.reply_to", "invalid/app.toml"),
        ("mailer.timeout_secs", "invalid/app.prod.toml"),
        ("mailer.transports[3]", "invalid/app.toml"),
        ("blog.title", "invalid/app.toml"),
        ("blog.posts_per_page", "env APP_BLOG__POSTS_PER_PAGE"),
        ("blog.feeds.main.path", "invalid/app.prod.toml"),
        ("blog.comments.notify_author", "invalid/app.toml"),
        ("newsletter.digest_days", "invalid/app.toml"),
    ];
    match registry.load(&sources) {
        Ok(_) => out.check(C, false, "the invalid fixture was accepted"),
        Err(report) => {
            for error in &report.errors {
                out.result(C, format!("reported: {error}"));
            }
            for (path, origin) in expected {
                let found = report
                    .errors
                    .iter()
                    .any(|e| e.path == path && e.origin.as_deref() == Some(origin));
                out.check(C, found, format!("{path} reported with origin {origin}"));
            }
            out.equal(C, "error count", &report.errors.len(), &expected.len(),
                "one report holds every error of every section, nothing extra");
        }
    }

    // A type error stops serde inside its section: the blog's title error is
    // hidden, the mailer's validation error is still reported, and the
    // cross-section rules are skipped.
    let sources = Sources::app_files(fixture("type-error"), None).display_root(config_root());
    match registry.load(&sources) {
        Ok(_) => out.check(C, false, "the type-error fixture was accepted"),
        Err(report) => {
            for error in &report.errors {
                out.result(C, format!("reported: {error}"));
            }
            for note in &report.notes {
                out.result(C, format!("note: {note}"));
            }
            let paths: Vec<&str> = report.errors.iter().map(|e| e.path.as_str()).collect();
            out.equal(C, "type-error fixture paths", &paths, &vec!["mailer.timeout_secs", "blog.posts_per_page"],
                "the type error is the only blog error; blog.title = \"\" goes unreported until it is fixed");
        }
    }
}
