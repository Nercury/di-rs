//! Authentication of operations: resolves the actor of every [`Op`] from its bearer token, and
//! denies writes that have none.
//!
//! The actor goes into the operation's field, where every other mod finds it: a hook of another
//! mod cannot read a child of this one.

use std::collections::HashMap;

use app_core::{Access, Authorize, Op, OpError};
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;

pub struct AuthPlugin {
    /// Each bearer token and the actor it stands for.
    pub tokens: HashMap<String, String>,
}

impl di::Plugin for AuthPlugin {
    fn register(self, builder: &mut di::Builder) {
        let AuthPlugin { tokens } = self;
        builder.attach(move |_, op: &mut Op| {
            let token = op
                .headers
                .get(AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.strip_prefix("Bearer "));
            op.actor = token.and_then(|token| tokens.get(token)).cloned();
        });
        builder.on_mut::<Authorize>(|_, op, verdict| {
            if op.access == Access::Write && op.actor.is_none() {
                verdict.deny(OpError::new(
                    StatusCode::UNAUTHORIZED,
                    "a write needs a known bearer token",
                ));
            }
        });
    }
}
