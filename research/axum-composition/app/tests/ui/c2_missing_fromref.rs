// Check 2: the app state lacks the users substate, and the users routes are mounted through
// their generic `routes::<S>()`, which states the `FromRef` requirement in its signature.
use axum::Router;
use axum::extract::FromRef;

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
        .merge(users::fromref::routes())
        .merge(audit::fromref::routes())
        .with_state(state);
}
