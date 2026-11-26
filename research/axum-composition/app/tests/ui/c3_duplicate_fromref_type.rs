// Check 3: two features need "a pool", one the primary and one a replica, both `db::Pool`.
// `FromRef` is keyed by type, so one app state cannot provide two values of the same type.
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
struct AppState {
    primary: db::Pool,
    replica: db::Pool,
}

fn main() {}
