//! Bridge crate between `users` and `audit` (approaches C and D): the only crate that knows
//! both. It adapts the audit recording service to the hooks the users feature publishes.
//! An app activates the integration by registering [`AuditUserEvents`]; apps without audit
//! never compile this crate.

use std::future::Future;
use std::pin::Pin;

use audit::AuditLog;
use users::{User, UserEvents, UserEventsAsync, UserEventsBoxed, audit_entry};

#[derive(Clone, Debug)]
pub struct AuditUserEvents {
    log: AuditLog,
}

impl AuditUserEvents {
    pub fn new(log: AuditLog) -> Self {
        AuditUserEvents { log }
    }
}

impl UserEvents for AuditUserEvents {
    fn user_created(&self, user: &User) {
        self.log.record(audit_entry(user));
    }
}

impl UserEventsAsync for AuditUserEvents {
    async fn user_created(&self, user: &User) {
        self.log.record(audit_entry(user));
    }
}

impl UserEventsBoxed for AuditUserEvents {
    fn user_created<'a>(&'a self, user: &'a User) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move { self.log.record(audit_entry(user)) })
    }
}
