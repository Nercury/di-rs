//! Check 2: failure modes when a feature's required state is not provided.
//!
//! State (`State<T>` + `FromRef`) is checked by the compiler; the error texts are captured by
//! the trybuild test and printed here. `Extension<T>` is only checked when a request reaches a
//! handler, so the runtime part below shows status codes and bodies.

use axum::http::header::CONTENT_TYPE;
use axum::routing::get;
use axum::{Extension, Router};

use crate::http;
use crate::report::Report;
use crate::snapshots;

pub fn run(report: &mut Report) {
    crate::runtime().block_on(async {
        let pool = db::Pool::open("mem:check2");

        // The app forgets the users Extension layer. This compiles.
        let app: Router = Router::new().merge(users::extension::routes());
        let reply = http::get(&app, "/users").await;
        report.check(
            "check2.extension_missing.fails_per_request",
            reply.status == 500,
            format_args!(
                "GET /users -> {} content-type={:?} body={:?}",
                reply.status,
                reply.header(CONTENT_TYPE.as_str()),
                reply.body
            ),
        );

        // Nothing validates the app at startup: only the routes that are hit fail.
        let app: Router = Router::new()
            .merge(users::extension::routes())
            .merge(audit::extension::routes())
            .layer(Extension(audit::AuditState::new(
                pool.clone(),
                audit::AuditLog::new(),
            )));
        let users_reply = http::get(&app, "/users").await;
        let audit_reply = http::get(&app, "/audit").await;
        report.check(
            "check2.extension_missing.other_routes_unaffected",
            users_reply.status == 500 && audit_reply.status == 200,
            format_args!(
                "GET /users -> {}, GET /audit -> {}",
                users_reply.status, audit_reply.status
            ),
        );

        // `layer` wraps only the routes added before it, so call order decides correctness.
        let state = users::UsersState::new(pool.clone());
        let layer_first: Router = Router::new()
            .layer(Extension(state.clone()))
            .merge(users::extension::routes());
        let layer_last: Router = Router::new()
            .merge(users::extension::routes())
            .layer(Extension(state));
        let first = http::get(&layer_first, "/users").await;
        let last = http::get(&layer_last, "/users").await;
        report.check(
            "check2.extension_layer_order",
            first.status == 500 && last.status == 200,
            format_args!(
                "layer then merge: GET /users -> {}; merge then layer: GET /users -> {}",
                first.status, last.status
            ),
        );

        // `Option<Extension<T>>` turns a missing extension into `None`, without any signal.
        let app: Router = Router::new().route("/probe", get(optional_audit_log));
        let absent = http::get(&app, "/probe").await;
        let app = app.layer(Extension(audit::AuditLog::new()));
        let present = http::get(&app, "/probe").await;
        report.check(
            "check2.optional_extension_is_silent",
            absent.status == 200 && absent.body == "absent" && present.body == "present",
            format_args!(
                "without layer -> {} {:?}; with layer -> {} {:?}",
                absent.status, absent.body, present.status, present.body
            ),
        );

        for probe in [
            "c2_missing_fromref",
            "c2_missing_fromref_annotated",
            "c2_missing_fromref_turbofish",
            "c2_handler_without_fromref",
            "c2_handler_without_fromref_annotated",
            "c2_inference_one_fromref_impl",
            "c2_inference_one_fromref_impl_annotated",
            "c2_inference_two_fromref_impls",
            "c2_state_type_mismatch",
            "c2_forgot_with_state",
        ] {
            snapshots::report(report, "check2", probe);
        }
    });
}

async fn optional_audit_log(log: Option<Extension<audit::AuditLog>>) -> &'static str {
    if log.is_some() { "present" } else { "absent" }
}
