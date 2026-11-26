// Check 4, approach A: with `users/audit` enabled (the app crate enables it), the users routes
// require the audit log in the app state; forgetting it is a compile error.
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
        .merge(users::bridge_feature::routes())
        .with_state(state);
}
