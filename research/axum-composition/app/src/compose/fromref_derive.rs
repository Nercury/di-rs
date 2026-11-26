//! One app state with `#[derive(FromRef)]`. Each feature contributes a substate field and its
//! generic `routes::<S>()`; handlers extract `State<UsersState>` / `State<AuditState>`.

use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)] // glue:shared
pub struct AppState { // glue:shared
    users: users::UsersState, // glue:users
    audit: audit::AuditState, // glue:audit
} // glue:shared

pub fn app(pool: db::Pool) -> Router {
    let state = AppState { // glue:shared
        users: users::UsersState::new(pool.clone()), // glue:users
        audit: audit::AuditState::new(pool, audit::AuditLog::new()), // glue:audit
    }; // glue:shared
    Router::new() // glue:shared
        .merge(users::fromref::routes()) // glue:users
        .merge(audit::fromref::routes()) // glue:audit
        .with_state(state) // glue:shared
}
