//! Check 5: async and fallible state construction happens before the router exists. Runs on a
//! paused tokio clock, so durations are exact multiples of `db::CONNECT_DELAY` (virtual time).

use std::time::Duration;

use tokio::time::Instant;

use crate::boot::{self, BootConfig, BootError};
use crate::http;
use crate::report::Report;
use crate::snapshots;

fn config(db_url: &str, audit_sink: Option<&str>) -> BootConfig {
    BootConfig {
        db_url: db_url.to_owned(),
        audit_sink: audit_sink.map(str::to_owned),
    }
}

fn delays(elapsed: Duration) -> f64 {
    elapsed.as_secs_f64() / db::CONNECT_DELAY.as_secs_f64()
}

fn near(elapsed: Duration, connects: f64) -> bool {
    (delays(elapsed) - connects).abs() < 0.1
}

pub fn run(report: &mut Report) {
    crate::paused_runtime().block_on(async {
        let healthy = config("mem:boot", Some("mem:audit"));

        let start = Instant::now();
        let sequential = boot::build_sequential(&healthy).await;
        let sequential_time = start.elapsed();
        let start = Instant::now();
        let concurrent = boot::build_concurrent(&healthy).await;
        let concurrent_time = start.elapsed();
        report.check(
            "check5.startup_order_is_written_by_the_app",
            sequential.is_ok()
                && concurrent.is_ok()
                && near(sequential_time, 3.0)
                && near(concurrent_time, 2.0),
            format_args!(
                "pool -> users -> audit sequentially: {sequential_time:?}; pool -> (users || audit) with try_join!: {concurrent_time:?}; one connect = {:?}",
                db::CONNECT_DELAY
            ),
        );

        let app = concurrent.unwrap();
        let created = http::post(&app, "/users", "carol").await;
        let audit = http::get(&app, "/audit").await;
        report.check(
            "check5.router_built_from_constructed_state_serves",
            created.status == 201 && audit.body == "user.created carol",
            format_args!("POST /users -> {}, GET /audit -> {:?}", created.status, audit.body),
        );

        let bad_audit = config("mem:boot", Some("bad:audit"));
        let start = Instant::now();
        let failed = boot::build_sequential(&bad_audit).await;
        let failed_time = start.elapsed();
        report.check(
            "check5.audit_failure_aborts_startup",
            matches!(failed, Err(BootError::Audit(_))),
            format_args!(
                "build_sequential -> Err({}) after {failed_time:?}; no router exists",
                failed.as_ref().err().map(ToString::to_string).unwrap_or_default()
            ),
        );

        let bad_db = config("bad:db", Some("mem:audit"));
        let failed = boot::build_concurrent(&bad_db).await;
        report.check(
            "check5.shared_dependency_failure_aborts_every_feature",
            matches!(failed, Err(BootError::Db(_))),
            format_args!(
                "build_concurrent -> Err({})",
                failed.as_ref().err().map(ToString::to_string).unwrap_or_default()
            ),
        );

        let degraded = boot::build_degrading(&bad_audit).await;
        let (app, warning) = degraded.expect("users still start");
        let created = http::post(&app, "/users", "dave").await;
        let audit = http::get(&app, "/audit").await;
        report.check(
            "check5.app_can_choose_to_degrade",
            warning.is_some() && created.status == 201 && audit.status == 404,
            format_args!(
                "warning={:?}, POST /users -> {}, GET /audit -> {}",
                warning.unwrap_or_default(),
                created.status,
                audit.status
            ),
        );

        let start = Instant::now();
        let lazy = boot::build_lazy(db::Pool::open("mem:lazy"), "mem:audit");
        let build_time = start.elapsed();
        let start = Instant::now();
        let first = http::get(&lazy, "/audit").await;
        let first_time = start.elapsed();
        let start = Instant::now();
        let second = http::get(&lazy, "/audit").await;
        let second_time = start.elapsed();
        report.check(
            "check5.lazy_state_moves_init_to_first_request",
            first.status == 200
                && second.status == 200
                && near(build_time, 0.0)
                && near(first_time, 1.0)
                && near(second_time, 0.0),
            format_args!(
                "build {build_time:?}; first GET /audit -> {} in {first_time:?}; second -> {} in {second_time:?}",
                first.status, second.status
            ),
        );

        let lazy = boot::build_lazy(db::Pool::open("mem:lazy"), "bad:audit");
        let start = Instant::now();
        let first = http::get(&lazy, "/audit").await;
        let first_time = start.elapsed();
        let start = Instant::now();
        let second = http::get(&lazy, "/audit").await;
        let second_time = start.elapsed();
        report.check(
            "check5.lazy_failure_is_a_500_on_every_request",
            first.status == 500 && second.status == 500 && near(second_time, 1.0),
            format_args!(
                "router built fine; first GET /audit -> {} {:?} in {first_time:?}; second -> {} in {second_time:?} (retried)",
                first.status, first.body, second.status
            ),
        );

        snapshots::report(report, "check5", "c5_unawaited_state");
    });
}
