// Check 4: an async hook trait (`async fn` / `-> impl Future`) is not dyn compatible, so a
// runtime-registered async hook needs a boxed future (`users::UserEventsBoxed`).
use std::sync::Arc;

fn main() {
    let _hook: Arc<dyn users::UserEventsAsync> =
        Arc::new(users_audit::AuditUserEvents::new(audit::AuditLog::new()));
}
