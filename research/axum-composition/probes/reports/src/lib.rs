//! Probe: a self-contained feature router built against db 0.2.

use axum::Router;
use axum::extract::State;
use axum::routing::get;

pub fn router(pool: db::Pool) -> Router {
    Router::new()
        .route("/reports", get(source))
        .with_state(pool)
}

async fn source(State(pool): State<db::Pool>) -> String {
    pool.url().to_owned()
}
