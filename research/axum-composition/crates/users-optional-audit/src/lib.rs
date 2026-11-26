//! Bridge approach B: the users feature written with a hard dependency on the audit crate and
//! a runtime-optional log taken from app state as `Option<AuditLog>` via `FromRef`.
//!
//! It reuses the domain type and list handler of `users`; only the create handler differs.
//! This is a separate crate because approach A (in `users`) depends on `audit` optionally and
//! B needs it unconditionally. One package cannot hold both: an unconditional dependency makes
//! the optional one pointless, and a renamed second entry for the same crate is rejected as
//! soon as both are active ("depends on crate `audit` multiple times with different names").

use audit::AuditLog;
use axum::Router;
use axum::extract::{FromRef, State};
use axum::http::StatusCode;
use axum::routing::get;
use users::{UsersState, audit_entry};

pub fn routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    UsersState: FromRef<S>,
    Option<AuditLog>: FromRef<S>,
{
    Router::new().route("/users", get(users::fromref::list).post(create))
}

async fn create(
    State(users): State<UsersState>,
    State(audit): State<Option<AuditLog>>,
    name: String,
) -> (StatusCode, String) {
    let user = users.create(&name);
    if let Some(log) = audit {
        log.record(audit_entry(&user));
    }
    (StatusCode::CREATED, user.id.to_string())
}
