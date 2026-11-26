// Check 2: the same missing substate when the app mounts a feature handler directly: the
// error is about the `Handler` trait, not about the missing `FromRef` impl.
use axum::Router;
use axum::extract::FromRef;
use axum::routing::get;

#[derive(Clone, FromRef)]
struct AppState {
    audit: audit::AuditState,
}

fn main() {
    let pool = db::Pool::open("mem:");
    let state = AppState {
        audit: audit::AuditState::new(pool, audit::AuditLog::new()),
    };
    let _app: Router = Router::new()
        .route("/users", get(users::fromref::list))
        .with_state(state);
}
