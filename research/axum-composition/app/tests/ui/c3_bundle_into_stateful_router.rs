// Check 3: a self-contained feature router has type `Router` (= `Router<()>`). It cannot be
// merged into a router whose own routes still need the app state; the app has to call
// `with_state` on its routes first, or the feature has to return a generic `Router<S>`.
use axum::Router;
use axum::extract::{FromRef, State};
use axum::routing::get;

#[derive(Clone, FromRef)]
struct AppState {
    audit: audit::AuditState,
}

async fn dashboard(State(audit): State<audit::AuditState>) -> String {
    audit.log().entries().len().to_string()
}

fn main() {
    let pool = db::Pool::open("mem:");
    let state = AppState {
        audit: audit::AuditState::new(pool.clone(), audit::AuditLog::new()),
    };
    let _app: Router = Router::new()
        .route("/", get(dashboard))
        .merge(users::bundle::router(pool))
        .with_state(state);
}
