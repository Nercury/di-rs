//! Route (b) feature that provides `Mail` and requires `Log`.
#![forbid(unsafe_code)]

use b_contracts::{Log, Mail, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct SmtpMail;

impl SmtpMail {
    pub fn new(log: &dyn Log) -> Self {
        log.log("b-mail: constructed with a Log");
        journal("b-mail");
        SmtpMail
    }
}

impl Mail for SmtpMail {
    fn send(&self, to: &str) -> String {
        format!("mail to {to}")
    }
}
