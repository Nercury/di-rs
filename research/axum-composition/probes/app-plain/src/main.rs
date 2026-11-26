//! Probe: an app without audit that mounts the users routes of bridge approach A. Its state has
//! no audit log, which is correct as long as `users/audit` is off. Built together with
//! `app-audited`, Cargo unifies features, `users` gets `audit`, and this crate stops compiling.

use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
struct PlainState {
    users: users::UsersState,
}

fn main() {
    let state = PlainState {
        users: users::UsersState::new(db::Pool::open("mem:plain")),
    };
    let _app: Router = Router::new()
        .merge(users::bridge_feature::routes::<PlainState>())
        .with_state(state);
    println!(
        "RESULT app-plain: users/audit compiled in = {}",
        users::bridge_feature::AUDIT_COMPILED_IN
    );
}
