//! Check 3: self-contained feature routers. Each feature exports `bundle::router(pool) ->
//! Router` with its state and middleware already applied, and the app composes them without
//! naming `UsersState` or `AuditState` ([`crate::compose::bundle`] imports neither). Then: what
//! happens around a shared dependency (the pool), shared paths, and overriding a route.

use axum::Router;
use axum::http::HeaderValue;
use axum::middleware;
use axum::response::Response;
use axum::routing::get;

use crate::glue;
use crate::http;
use crate::panics;
use crate::report::Report;
use crate::snapshots;

pub fn run(report: &mut Report) {
    crate::runtime().block_on(async {
        let pools_before = db::Pool::created_count();
        let pool = db::Pool::open("mem:check3");
        let app = crate::compose::bundle::app(pool.clone());
        let pools_created = db::Pool::created_count() - pools_before;

        let created = http::post(&app, "/users", "bob").await;
        let listed = http::get(&app, "/users").await;
        let audit = http::get(&app, "/audit").await;
        report.check(
            "check3.compose_without_naming_feature_types",
            created.status == 201 && listed.body == "bob" && audit.status == 200,
            format_args!(
                "POST /users -> {}, GET /users -> {:?}, GET /audit -> {}",
                created.status, listed.body, audit.status
            ),
        );

        report.check(
            "check3.feature_middleware_stays_with_its_routes",
            listed.header("x-feature") == "users" && audit.header("x-feature") == "audit",
            format_args!(
                "GET /users x-feature={:?}, GET /audit x-feature={:?}",
                listed.header("x-feature"),
                audit.header("x-feature")
            ),
        );

        let wrapped = crate::compose::bundle::app(pool.clone())
            .layer(middleware::map_response(tag_app_response));
        let users_wrapped = http::get(&wrapped, "/users").await;
        let audit_wrapped = http::get(&wrapped, "/audit").await;
        report.check(
            "check3.app_layer_after_merge_reaches_every_feature",
            users_wrapped.header("x-app") == "1" && audit_wrapped.header("x-app") == "1",
            format_args!(
                "x-app on /users={:?}, on /audit={:?}",
                users_wrapped.header("x-app"),
                audit_wrapped.header("x-app")
            ),
        );

        let users_pool = http::get(&app, "/users/pool").await;
        let audit_pool = http::get(&app, "/audit/pool").await;
        report.check(
            "check3.shared_pool_passed_in",
            pools_created == 1 && users_pool.body == audit_pool.body,
            format_args!(
                "pools created={pools_created}, users pool id={}, audit pool id={}",
                users_pool.body, audit_pool.body
            ),
        );

        let before = db::Pool::created_count();
        let app = Router::new()
            .merge(users::bundle::router_from_url("mem:check3"))
            .merge(audit::bundle::router_from_url("mem:check3"));
        let created = db::Pool::created_count() - before;
        let users_pool = http::get(&app, "/users/pool").await;
        let audit_pool = http::get(&app, "/audit/pool").await;
        report.check(
            "check3.features_opening_their_own_pool_duplicate_it",
            created == 2 && users_pool.body != audit_pool.body,
            format_args!(
                "same url, pools created={created}, users pool id={}, audit pool id={}",
                users_pool.body, audit_pool.body
            ),
        );

        let conflict = panics::catch(|| {
            Router::<()>::new()
                .merge(users::bundle::health_router())
                .merge(audit::bundle::health_router())
        });
        report.check(
            "check3.same_path_from_two_features_panics_at_startup",
            conflict.is_err(),
            format_args!("merge -> panic {:?}", conflict.err().unwrap_or_default()),
        );

        let override_pool = pool.clone();
        let overridden = panics::catch(move || {
            Router::new()
                .merge(users::bundle::router(override_pool))
                .route("/users", get(|| async { "app's own user list" }))
        });
        report.check(
            "check3.app_cannot_override_feature_route",
            overridden.is_err(),
            format_args!(
                "route(\"/users\") after merge -> panic {:?}",
                overridden.err().unwrap_or_default()
            ),
        );

        let bridged = crate::compose::bundle_bridged::app(pool.clone());
        http::post(&bridged, "/users", "erin").await;
        let audit = http::get(&bridged, "/audit").await;
        let counts = glue::count(include_str!("../compose/bundle_bridged.rs"));
        report.check(
            "check3.cross_feature_service_needs_app_wiring",
            audit.body == "user.created erin",
            format_args!(
                "GET /audit -> {:?}; glue lines per feature: users={} audit={} bridge={} (plain bundles: 1 each)",
                audit.body,
                glue::get(&counts, "users"),
                glue::get(&counts, "audit"),
                glue::get(&counts, "bridge"),
            ),
        );

        let nested = Router::new()
            .nest("/u", users::bundle::health_router())
            .nest("/a", audit::bundle::health_router());
        let users_health = http::get(&nested, "/u/health").await;
        let audit_health = http::get(&nested, "/a/health").await;
        report.check(
            "check3.nest_under_prefixes_avoids_conflict",
            users_health.body == "users ok" && audit_health.body == "audit ok",
            format_args!(
                "GET /u/health -> {:?}, GET /a/health -> {:?}",
                users_health.body, audit_health.body
            ),
        );

        for probe in ["c3_bundle_into_stateful_router", "c3_duplicate_fromref_type"] {
            snapshots::report(report, "check3", probe);
        }
    });
}

async fn tag_app_response(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert("x-app", HeaderValue::from_static("1"));
    response
}
