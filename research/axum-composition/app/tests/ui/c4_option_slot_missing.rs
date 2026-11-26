// Check 4, approach B: the slot `Option<AuditLog>` must exist in the app state (it may hold
// `None`); leaving it out is a compile error.
use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
struct AppState {
    users: users::UsersState,
}

fn main() {
    let state = AppState {
        users: users::UsersState::new(db::Pool::open("mem:")),
    };
    let _app: Router = Router::new()
        .merge(users_optional_audit::routes())
        .with_state(state);
}
