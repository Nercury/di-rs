//! Feature handlers read `Extension<T>`; the app inserts each feature's state with a layer.
//! Nothing at compile time connects a route to the layer it needs (check 2).

use axum::{Extension, Router};

pub fn app(pool: db::Pool) -> Router {
    let users = users::UsersState::new(pool.clone()); // glue:users
    let audit = audit::AuditState::new(pool, audit::AuditLog::new()); // glue:audit
    Router::new() // glue:shared
        .merge(users::extension::routes()) // glue:users
        .merge(audit::extension::routes()) // glue:audit
        .layer(Extension(users)) // glue:users
        .layer(Extension(audit)) // glue:audit
}
