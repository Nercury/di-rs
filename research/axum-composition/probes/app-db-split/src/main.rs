//! Probe: two self-contained features share one pool, but `users` was built against db 0.1 and
//! `reports` against db 0.2. The pool types differ, so the app cannot hand the same pool to both.

use axum::Router;

fn main() {
    let pool = db::Pool::open("mem:shared");
    let _app: Router = Router::new()
        .merge(users::bundle::router(pool.clone()))
        .merge(reports::router(pool));
}
