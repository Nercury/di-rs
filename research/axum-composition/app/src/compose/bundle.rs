//! Self-contained feature routers (check 3): each feature builds its state and middleware from
//! the shared pool and returns `Router`. The app never names `UsersState` or `AuditState`.

use axum::Router;

pub fn app(pool: db::Pool) -> Router {
    Router::new() // glue:shared
        .merge(users::bundle::router(pool.clone())) // glue:users
        .merge(audit::bundle::router(pool)) // glue:audit
}
