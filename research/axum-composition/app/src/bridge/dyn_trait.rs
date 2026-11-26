//! Approach C: the app registers a `users::UserEvents` trait object. With audit present it is
//! the `users-audit` bridge; without audit it is the no-op hook. Users and audit never refer to
//! each other; only the bridge crate and the app know both.

use axum::Router;
use axum::extract::FromRef;
use users::bridge_dyn::EventsHandle;

#[derive(Clone, FromRef)]
pub struct AppState {
    users: users::UsersState,
    events: EventsHandle,
}

pub fn app(pool: db::Pool, audit: Option<audit::AuditState>) -> Router {
    let events = match &audit {
        Some(audit) => EventsHandle::new(users_audit::AuditUserEvents::new(audit.log().clone())),
        None => EventsHandle::none(),
    };
    let state = AppState {
        users: users::UsersState::new(pool),
        events,
    };
    let mut router = Router::new().merge(users::bridge_dyn::routes());
    if let Some(audit) = audit {
        router = router.merge(audit::with_state::router(audit));
    }
    router.with_state(state)
}
