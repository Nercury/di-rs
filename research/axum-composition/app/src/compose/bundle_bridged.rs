//! Self-contained feature routers that also integrate (check 3): users reports to audit. The
//! audit log has to exist before both routers, so the app creates it, wraps it in the bridge
//! hook, and passes it to each feature. The app now names `AuditLog`, `EventsHandle` and
//! `AuditUserEvents`.

use axum::Router;

pub fn app(pool: db::Pool) -> Router {
    let log = audit::AuditLog::new(); // glue:audit
    let hook = users_audit::AuditUserEvents::new(log.clone()); // glue:bridge
    let events = users::bridge_dyn::EventsHandle::new(hook); // glue:bridge
    Router::new() // glue:shared
        .merge(users::bundle::router_with_events(pool.clone(), events)) // glue:users
        .merge(audit::bundle::router_with_log(pool, log)) // glue:audit
}
