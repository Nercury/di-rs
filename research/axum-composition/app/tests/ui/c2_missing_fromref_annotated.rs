// Check 2: as `c2_missing_fromref`, but the router's state type is annotated up front.
// `merge` takes `R: Into<Router<S>>`, so the feature call still gets its own `S` inferred.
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
    let _app: Router = Router::<AppState>::new()
        .merge(users::fromref::routes())
        .merge(audit::fromref::routes())
        .with_state(state);
}
