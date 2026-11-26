// Check 2: state type mismatch. A feature router that still needs its own state type
// (`Router<UsersState>`) cannot be merged into a router that needs the app state.
use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
struct AppState {
    users: users::UsersState,
}

fn main() {
    let feature: Router<users::UsersState> = users::fromref::routes();
    let _app: Router<AppState> = Router::new().merge(feature);
}
