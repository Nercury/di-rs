//! Check 4: the users->audit bridge ("record user actions only if audit is present"), four
//! ways, and what each costs.
//!
//! - A: Cargo feature `users/audit` (optional dependency, direct call, compile-time required).
//! - B: `Option<AuditLog>` via `FromRef` (`users-optional-audit`, hard dependency on audit).
//! - C: `Arc<dyn UserEvents>` registered by the app (bridge crate `users-audit`).
//! - D: generic hook type named by the app (bridge crate `users-audit`, static dispatch).

use std::mem::size_of;
use std::sync::Arc;

use audit::AuditLog;
use axum::Router;
use users::{User, UserEvents, UserEventsAsync, UserEventsBoxed};
use users_audit::AuditUserEvents;

use crate::alloc_count::allocations;
use crate::bridge;
use crate::http;
use crate::report::Report;
use crate::snapshots;

type Build = fn(db::Pool, Option<audit::AuditState>) -> Router;

const CALLS: usize = 1000;

pub fn run(report: &mut Report) {
    crate::runtime().block_on(async {
        let entry = users::audit_entry(&user("alice"));

        let pool = db::Pool::open("mem:check4");
        let audit = audit::AuditState::new(pool.clone(), AuditLog::new());
        let log = audit.log().clone();
        let app = bridge::feature::app(pool, audit);
        http::post(&app, "/users", "alice").await;
        let listed = http::get(&app, "/audit").await;
        report.check(
            "check4.A_cargo_feature.audit_present",
            log.entries() == [entry.clone()] && listed.body == entry,
            format_args!(
                "users/audit compiled in={}, GET /audit -> {:?} (the absent case needs another build graph: see the probes test)",
                users::bridge_feature::AUDIT_COMPILED_IN,
                listed.body
            ),
        );

        let approaches: [(&str, Build); 3] = [
            ("B_option_fromref", bridge::option::app),
            ("C_dyn_trait", bridge::dyn_trait::app),
            ("D_generic", bridge::generic::app),
        ];
        for (name, build) in approaches {
            let pool = db::Pool::open("mem:check4");
            let audit = audit::AuditState::new(pool.clone(), AuditLog::new());
            let log = audit.log().clone();
            let app = build(pool.clone(), Some(audit));
            http::post(&app, "/users", "alice").await;
            let listed = http::get(&app, "/audit").await;
            report.check(
                &format!("check4.{name}.audit_present"),
                log.entries() == [entry.clone()] && listed.body == entry,
                format_args!("GET /audit -> {:?}", listed.body),
            );

            let app = build(pool, None);
            let created = http::post(&app, "/users", "bob").await;
            let listed = http::get(&app, "/users").await;
            let audit_route = http::get(&app, "/audit").await;
            report.check(
                &format!("check4.{name}.audit_absent"),
                created.status == 201 && listed.body == "bob" && audit_route.status == 404,
                format_args!(
                    "POST /users -> {}, GET /users -> {:?}, GET /audit -> {}",
                    created.status, listed.body, audit_route.status
                ),
            );
        }

        report.result(
            "check4.size_of_bridge_state",
            format_args!(
                "AuditLog={} Option<AuditLog>={} EventsHandle(Arc<dyn UserEvents>)={} AuditUserEvents={} NoEvents={} (bytes, cloned into every request that extracts them)",
                size_of::<AuditLog>(),
                size_of::<Option<AuditLog>>(),
                size_of::<users::bridge_dyn::EventsHandle>(),
                size_of::<AuditUserEvents>(),
                size_of::<users::NoEvents>(),
            ),
        );

        measure_hook_allocations(report).await;

        for probe in [
            "c4_feature_bridge_missing_log",
            "c4_feature_bridge_missing_log_turbofish",
            "c4_option_slot_missing",
            "c4_generic_hook_unnamed",
            "c4_async_hook_as_dyn",
        ] {
            snapshots::report(report, "check4", probe);
        }
    });
}

fn user(name: &str) -> User {
    User {
        id: 1,
        name: name.to_owned(),
    }
}

fn per_call(before: usize) -> f64 {
    (allocations() - before) as f64 / CALLS as f64
}

fn call_static<E: UserEvents>(events: &E, user: &User) {
    events.user_created(user);
}

async fn call_static_async<E: UserEventsAsync>(events: &E, user: &User) {
    events.user_created(user).await;
}

/// Heap allocations per hook call. Every variant records the same entry (one `String`), so
/// differences come from the dispatch mechanism.
async fn measure_hook_allocations(report: &mut Report) {
    let user = user("alice");

    let log = AuditLog::new();
    let before = allocations();
    for _ in 0..CALLS {
        log.record(users::audit_entry(&user));
    }
    let direct = per_call(before);

    let events = AuditUserEvents::new(AuditLog::new());
    let before = allocations();
    for _ in 0..CALLS {
        call_static(&events, &user);
    }
    let generic = per_call(before);

    let events: Arc<dyn UserEvents> = Arc::new(AuditUserEvents::new(AuditLog::new()));
    let before = allocations();
    for _ in 0..CALLS {
        events.user_created(&user);
    }
    let dynamic = per_call(before);

    let events = AuditUserEvents::new(AuditLog::new());
    let before = allocations();
    for _ in 0..CALLS {
        call_static_async(&events, &user).await;
    }
    let generic_async = per_call(before);

    let events: Arc<dyn UserEventsBoxed> = Arc::new(AuditUserEvents::new(AuditLog::new()));
    let before = allocations();
    for _ in 0..CALLS {
        events.user_created(&user).await;
    }
    let dynamic_async = per_call(before);

    report.result(
        "check4.heap_allocations_per_hook_call",
        format_args!(
            "direct AuditLog::record (A, B)={direct:.2}, generic sync (D)={generic:.2}, dyn sync (C)={dynamic:.2}, generic async fn (D)={generic_async:.2}, dyn async boxed future (C)={dynamic_async:.2}"
        ),
    );
    report.check(
        "check4.only_dyn_async_allocates_extra",
        (dynamic_async - direct - 1.0).abs() < 0.05
            && (generic - direct).abs() < 0.05
            && (dynamic - direct).abs() < 0.05
            && (generic_async - direct).abs() < 0.05,
        "sync dyn and generic hooks cost no allocation beyond the entry; a dyn async hook adds one Box per call",
    );
}
