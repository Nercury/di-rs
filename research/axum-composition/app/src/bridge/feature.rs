//! Approach A: the app enables the `users/audit` Cargo feature (see app/Cargo.toml). The users
//! routes then require `audit::AuditLog` in the app state, checked at compile time; there is no
//! "audit absent" variant inside this build because the feature is on for the whole build graph.

use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
pub struct AppState {
    users: users::UsersState,
    audit_log: audit::AuditLog,
    audit: audit::AuditState,
}

pub fn app(pool: db::Pool, audit: audit::AuditState) -> Router {
    let state = AppState {
        users: users::UsersState::new(pool),
        audit_log: audit.log().clone(),
        audit,
    };
    Router::new()
        .merge(users::bridge_feature::routes())
        .merge(audit::fromref::routes())
        .with_state(state)
}
