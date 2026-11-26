//! One app state with hand-written `FromRef` impls (no `macros` feature): the same wiring as
//! the derive, spelled out per feature.

use axum::Router;
use axum::extract::FromRef;

#[derive(Clone)] // glue:shared
pub struct AppState { // glue:shared
    users: users::UsersState, // glue:users
    audit: audit::AuditState, // glue:audit
} // glue:shared

impl FromRef<AppState> for users::UsersState { // glue:users
    fn from_ref(state: &AppState) -> Self { // glue:users
        state.users.clone() // glue:users
    } // glue:users
} // glue:users

impl FromRef<AppState> for audit::AuditState { // glue:audit
    fn from_ref(state: &AppState) -> Self { // glue:audit
        state.audit.clone() // glue:audit
    } // glue:audit
} // glue:audit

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
