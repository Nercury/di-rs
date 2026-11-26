// Check 4, approach D: the hook type cannot be inferred from the app state, because any number
// of types could implement `FromRef<AppState>`; the app must name it.
use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
struct AppState {
    users: users::UsersState,
    events: users_audit::AuditUserEvents,
}

fn main() {
    let state = AppState {
        users: users::UsersState::new(db::Pool::open("mem:")),
        events: users_audit::AuditUserEvents::new(audit::AuditLog::new()),
    };
    let _app: Router = Router::new()
        .merge(users::bridge_generic::routes())
        .with_state(state);
}
