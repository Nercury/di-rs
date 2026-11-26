//! The `mailer` feature: owns the `mailer` section. Other features prepend
//! defaults into it (a sender, transports, headers) without depending on it.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use config_kernel::{Feature, NodeRule};
use serde::{Deserialize, Serialize};

/// Mail delivery.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, garde::Validate, schemars::JsonSchema)]
#[serde(default)]
pub struct MailerConfig {
    /// Transport DSN. Mail cannot be sent without one.
    #[garde(length(min = 1))]
    pub dsn: String,
    /// Sender address for messages that set none.
    #[garde(custom(email_or_empty))]
    pub from: String,
    /// Reply-To address added to every message.
    #[garde(custom(email_or_empty))]
    pub reply_to: String,
    /// Seconds to wait for the transport.
    #[garde(range(min = 1, max = 300))]
    pub timeout_secs: u32,
    /// Transports tried in order.
    #[garde(length(min = 1), inner(length(min = 1)))]
    pub transports: Vec<String>,
    /// Headers added to every message.
    #[garde(skip)]
    pub headers: BTreeMap<String, String>,
}

impl Default for MailerConfig {
    fn default() -> Self {
        MailerConfig {
            dsn: String::new(),
            from: String::new(),
            reply_to: String::new(),
            timeout_secs: 10,
            transports: vec!["sendmail".to_string()],
            headers: BTreeMap::new(),
        }
    }
}

fn email_or_empty(value: &str, _: &()) -> garde::Result {
    let valid = match value.split_once('@') {
        _ if value.is_empty() => true,
        Some((local, domain)) => !local.is_empty() && domain.contains('.') && !domain.contains('@'),
        None => false,
    };
    if valid {
        Ok(())
    } else {
        Err(garde::Error::new("not an email address"))
    }
}

pub struct Mailer;

impl Feature for Mailer {
    const KEY: &'static str = "mailer";
    type Config = MailerConfig;
    // Entries from prepends, the app file, the profile file and env all count.
    const MERGE_RULES: &'static [(&'static str, NodeRule)] = &[("transports", NodeRule::Append)];
}
