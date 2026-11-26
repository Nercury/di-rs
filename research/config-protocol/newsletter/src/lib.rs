//! The `newsletter` feature: owns the `newsletter` section and prepends into the
//! `mailer` section the same keys as the blog, so registration order decides
//! which prepend wins.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use config_kernel::{Feature, Prepends};
use serde::{Deserialize, Serialize};

/// The newsletter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, garde::Validate, schemars::JsonSchema)]
#[serde(default)]
pub struct NewsletterConfig {
    /// List name shown in subscription emails.
    #[garde(length(min = 1))]
    pub list_name: String,
    /// Days between digests.
    #[garde(range(min = 1, max = 31))]
    pub digest_days: u32,
}

impl Default for NewsletterConfig {
    fn default() -> Self {
        NewsletterConfig {
            list_name: "News".to_string(),
            digest_days: 7,
        }
    }
}

#[derive(Serialize)]
struct MailerDefaults {
    from: &'static str,
    transports: [&'static str; 1],
    headers: BTreeMap<&'static str, &'static str>,
}

pub struct Newsletter;

impl Feature for Newsletter {
    const KEY: &'static str = "newsletter";
    type Config = NewsletterConfig;

    fn prepend(prepends: &mut Prepends) {
        prepends.section(
            "mailer",
            MailerDefaults {
                from: "news@example.com",
                transports: ["newsletter-queue"],
                headers: BTreeMap::from([("X-Newsletter", "1"), ("X-Blog", "newsletter")]),
            },
        );
    }
}
