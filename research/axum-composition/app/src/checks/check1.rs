//! Check 1: idiomatic composition options. For each style in [`crate::compose`]: the composed
//! app serves both features, the glue lines the app author writes per feature, and how many
//! times each feature's state is cloned.
//!
//! Clone counts are taken the way `axum::serve` runs a router: it calls
//! `router.clone().with_state(())` once per connection (turning every handler into a `Route`),
//! then serves requests on that. Calling `oneshot` on the router as built skips that step and
//! re-applies layers on every request, which inflates the Extension style's numbers.

use axum::Router;

use crate::compose::STYLES;
use crate::glue;
use crate::http;
use crate::report::Report;

fn clone_counts() -> (usize, usize) {
    (
        users::UsersState::clone_count(),
        audit::AuditState::clone_count(),
    )
}

fn since(before: (usize, usize)) -> (usize, usize) {
    let now = clone_counts();
    (now.0 - before.0, now.1 - before.1)
}

pub fn run(report: &mut Report) {
    crate::runtime().block_on(async {
        for style in &STYLES {
            let app = (style.build)(db::Pool::open("mem:check1"));

            let created = http::post(&app, "/users", "alice").await;
            let listed = http::get(&app, "/users").await;
            let audit = http::get(&app, "/audit").await;
            report.check(
                &format!("check1.{}.serves_both_features", style.name),
                created.status == 201 && listed.body == "alice" && audit.status == 200,
                format_args!(
                    "POST /users -> {}, GET /users -> {} {:?}, GET /audit -> {}",
                    created.status, listed.status, listed.body, audit.status
                ),
            );

            let counts = glue::count(style.source);
            report.result(
                &format!("check1.{}.glue_lines", style.name),
                format_args!(
                    "per feature: users={} audit={}; once per app: {}",
                    glue::get(&counts, "users"),
                    glue::get(&counts, "audit"),
                    glue::get(&counts, "shared"),
                ),
            );

            let before = clone_counts();
            let served: Router = app.clone().with_state(());
            let (users_conn, audit_conn) = since(before);
            let before = clone_counts();
            http::get(&served, "/users").await;
            let (users_req, audit_req) = since(before);
            report.result(
                &format!("check1.{}.state_clones", style.name),
                format_args!(
                    "per connection: UsersState {users_conn}x AuditState {audit_conn}x; per GET /users: UsersState {users_req}x AuditState {audit_req}x"
                ),
            );
        }
    });
}
