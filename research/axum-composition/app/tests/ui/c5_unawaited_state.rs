// Check 5: router state is a value. An async constructor returns a future, which the router
// cannot take in its place; the `.await` (and its error handling) must happen before.
use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
struct AppState {
    users: users::UsersState,
}

fn main() {
    let pool = db::Pool::open("mem:");
    let _app: Router = Router::new()
        .merge(users::fromref::routes())
        .with_state(users::UsersState::connect(&pool));
}
