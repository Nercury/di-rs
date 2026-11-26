// Check 2: as `c2_missing_fromref`, but the app names its state type on the feature call.
// Annotating the router instead does not reach the bound, because `merge` is generic over `R`
// (see `c2_missing_fromref_annotated`).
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
        .merge(users::fromref::routes::<AppState>())
        .merge(audit::fromref::routes())
        .with_state(state);
}
