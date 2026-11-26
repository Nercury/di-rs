//! One app state behind an `Arc`, with hand-written `FromRef` impls. axum clones the whole app
//! state twice per request; with a derived `FromRef` struct that clones every feature's
//! substate, with `Arc` it is one refcount bump. The derive cannot generate this (the impls
//! must read through the `Arc`), so each feature costs a manual impl again.

use std::sync::Arc;

use axum::Router;
use axum::extract::FromRef;

#[derive(Clone)] // glue:shared
pub struct AppState(Arc<Inner>); // glue:shared

pub struct Inner { // glue:shared
    users: users::UsersState, // glue:users
    audit: audit::AuditState, // glue:audit
} // glue:shared

impl FromRef<AppState> for users::UsersState { // glue:users
    fn from_ref(state: &AppState) -> Self { // glue:users
        state.0.users.clone() // glue:users
    } // glue:users
} // glue:users

impl FromRef<AppState> for audit::AuditState { // glue:audit
    fn from_ref(state: &AppState) -> Self { // glue:audit
        state.0.audit.clone() // glue:audit
    } // glue:audit
} // glue:audit

pub fn app(pool: db::Pool) -> Router {
    let state = AppState(Arc::new(Inner { // glue:shared
        users: users::UsersState::new(pool.clone()), // glue:users
        audit: audit::AuditState::new(pool, audit::AuditLog::new()), // glue:audit
    })); // glue:shared
    Router::new() // glue:shared
        .merge(users::fromref::routes()) // glue:users
        .merge(audit::fromref::routes()) // glue:audit
        .with_state(state) // glue:shared
}
