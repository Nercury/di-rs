//! Probe: an app with audit. It enables `users/audit` and provides the audit log that the users
//! routes then require.

use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
struct AuditedState {
    users: users::UsersState,
    log: audit::AuditLog,
}

fn main() {
    let state = AuditedState {
        users: users::UsersState::new(db::Pool::open("mem:audited")),
        log: audit::AuditLog::new(),
    };
    let _app: Router = Router::new()
        .merge(users::bridge_feature::routes::<AuditedState>())
        .with_state(state);
    println!(
        "RESULT app-audited: users/audit compiled in = {}",
        users::bridge_feature::AUDIT_COMPILED_IN
    );
}
