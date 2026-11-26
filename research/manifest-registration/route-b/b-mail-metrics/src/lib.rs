//! Route (b) feature that bridges b-mail and b-metrics while depending on neither, only on
//! their contracts. The app wires it when both `Mail` and `Metrics` are provided and
//! otherwise never names it, so it is not linked.
#![forbid(unsafe_code)]

use b_contracts::{Mail, Metrics, journal};

#[registry::linkme::distributed_slice(registry::FEATURES)]
#[linkme(crate = registry::linkme)]
static FEATURE: registry::Feature = registry::Feature { package: env!("CARGO_PKG_NAME") };

pub struct MailMetrics;

impl MailMetrics {
    pub fn new(mail: &dyn Mail, metrics: &dyn Metrics) -> Self {
        let _ = mail.send("metrics-bridge");
        metrics.incr("mail.sent");
        journal("b-mail-metrics");
        MailMetrics
    }
}
