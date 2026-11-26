//! Approach B: `users-optional-audit` reads `Option<AuditLog>` from the app state. Presence is
//! decided at runtime by the app. The audit routes need `AuditState`, which an `Option` field
//! cannot provide through `FromRef`, so they are merged conditionally in the with-state style.

use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
pub struct AppState {
    users: users::UsersState,
    audit: Option<audit::AuditLog>,
}

pub fn app(pool: db::Pool, audit: Option<audit::AuditState>) -> Router {
    let state = AppState {
        users: users::UsersState::new(pool),
        audit: audit.as_ref().map(|a| a.log().clone()),
    };
    let mut router = Router::new().merge(users_optional_audit::routes());
    if let Some(audit) = audit {
        router = router.merge(audit::with_state::router(audit));
    }
    router.with_state(state)
}
