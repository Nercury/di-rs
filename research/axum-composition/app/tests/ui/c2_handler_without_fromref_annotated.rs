// Check 2: as `c2_handler_without_fromref`, but the router's state type is annotated up front.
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
    let _app: Router = Router::<AppState>::new()
        .route("/users", get(users::fromref::list))
        .with_state(state);
}
