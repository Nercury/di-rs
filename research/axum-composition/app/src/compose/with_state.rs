//! Each feature router gets its own state with `with_state` inside the feature; the app only
//! constructs the states and merges the routers. There is no app state type.

use axum::Router;

pub fn app(pool: db::Pool) -> Router {
    let users = users::UsersState::new(pool.clone()); // glue:users
    let audit = audit::AuditState::new(pool, audit::AuditLog::new()); // glue:audit
    Router::new() // glue:shared
        .merge(users::with_state::router(users)) // glue:users
        .merge(audit::with_state::router(audit)) // glue:audit
}
