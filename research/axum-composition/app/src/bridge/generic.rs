//! Approach D: the app names the hook type when it mounts the users routes. "Audit present" and
//! "audit absent" are different app state types, so a runtime choice means compiling both
//! routers and picking one.

use axum::Router;
use axum::extract::FromRef;
use users::NoEvents;
use users_audit::AuditUserEvents;

#[derive(Clone, FromRef)]
pub struct AuditedState {
    users: users::UsersState,
    events: AuditUserEvents,
}

#[derive(Clone, FromRef)]
pub struct PlainState {
    users: users::UsersState,
    events: NoEvents,
}

pub fn app(pool: db::Pool, audit: Option<audit::AuditState>) -> Router {
    match audit {
        Some(audit) => {
            let state = AuditedState {
                users: users::UsersState::new(pool),
                events: AuditUserEvents::new(audit.log().clone()),
            };
            Router::new()
                .merge(users::bridge_generic::routes::<_, AuditUserEvents>())
                .merge(audit::with_state::router(audit))
                .with_state(state)
        }
        None => {
            let state = PlainState {
                users: users::UsersState::new(pool),
                events: NoEvents,
            };
            Router::new()
                .merge(users::bridge_generic::routes::<_, NoEvents>())
                .with_state(state)
        }
    }
}
