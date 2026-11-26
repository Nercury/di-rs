// Check 4, approach A: as `c4_feature_bridge_missing_log`, but the app names its state type on
// the feature call, so the error names the missing audit log directly.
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
        .merge(users::bridge_feature::routes::<AppState>())
        .with_state(state);
}
