//! The `blog` feature: owns the `blog` section, prepends defaults into the
//! `mailer` section by key (no crate dependency on the mailer), and checks a
//! rule that spans both sections.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use config_kernel::{Errors, Feature, NodeRule, Prepends, Sections};
use serde::{Deserialize, Serialize};

/// The blog.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, garde::Validate, schemars::JsonSchema)]
#[serde(default)]
pub struct BlogConfig {
    /// Title shown in the page header and in feeds.
    #[garde(length(min = 1, max = 80))]
    pub title: String,
    /// Posts per listing page.
    #[garde(range(min = 1, max = 100))]
    pub posts_per_page: u32,
    /// Tags authors may use.
    #[garde(inner(length(min = 1)))]
    pub allowed_tags: Vec<String>,
    /// Feeds by name.
    #[garde(dive)]
    pub feeds: BTreeMap<String, Feed>,
    /// Comments under posts.
    #[garde(dive)]
    pub comments: Comments,
}

impl Default for BlogConfig {
    fn default() -> Self {
        BlogConfig {
            title: "My blog".to_string(),
            posts_per_page: 10,
            allowed_tags: vec!["news".to_string(), "release".to_string()],
            feeds: BTreeMap::from([(
                "default".to_string(),
                Feed {
                    path: "/feed.xml".to_string(),
                },
            )]),
            comments: Comments::default(),
        }
    }
}

/// One feed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, garde::Validate, schemars::JsonSchema)]
#[serde(default)]
pub struct Feed {
    /// URL path the feed is served at.
    #[garde(prefix("/"))]
    pub path: String,
}

/// Comments under posts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, garde::Validate, schemars::JsonSchema)]
#[serde(default)]
pub struct Comments {
    /// Whether readers can comment.
    #[garde(skip)]
    pub enabled: bool,
    /// Hold new comments until a moderator approves them.
    #[garde(skip)]
    pub moderation: bool,
    /// Email the author about each new comment. Needs the mailer feature and a
    /// sender address.
    #[garde(skip)]
    pub notify_author: bool,
}

/// What the blog prepends into the mailer section. The app file and env still
/// override these values; another feature registered earlier would win.
#[derive(Serialize)]
struct MailerDefaults {
    from: &'static str,
    reply_to: &'static str,
    transports: [&'static str; 1],
    headers: BTreeMap<&'static str, &'static str>,
}

pub struct Blog;

impl Feature for Blog {
    const KEY: &'static str = "blog";
    type Config = BlogConfig;
    // A source that sets `feeds` replaces the whole map (Symfony
    // `performNoDeepMerging()`); without the rule figment merges maps key by key.
    const MERGE_RULES: &'static [(&'static str, NodeRule)] = &[("feeds", NodeRule::Replace)];

    fn prepend(prepends: &mut Prepends) {
        prepends.section(
            "mailer",
            MailerDefaults {
                from: "blog@example.com",
                reply_to: "blog-replies@example.com",
                transports: ["blog-queue"],
                headers: BTreeMap::from([("X-Blog", "1")]),
            },
        );
    }

    fn check(sections: &Sections, errors: &mut Errors) {
        let Some(blog) = sections.get::<BlogConfig>() else {
            return;
        };
        if !blog.comments.notify_author {
            return;
        }
        if !sections.is_registered("mailer") {
            errors.add(
                "blog.comments.notify_author",
                "needs the `mailer` feature, which is not registered",
            );
            return;
        }
        let from = sections.raw("mailer.from");
        if from.as_ref().and_then(|v| v.as_str()).is_none_or(str::is_empty) {
            errors.add("blog.comments.notify_author", "needs `mailer.from`, which is empty");
        }
    }
}
