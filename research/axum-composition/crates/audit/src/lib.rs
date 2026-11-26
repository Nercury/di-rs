//! Feature crate `audit`: a recording service ([`AuditLog`]), the feature's own state type
//! ([`AuditState`]), and routes that list recorded entries.
//!
//! The routes are offered in every composition style the app crate compares, so the app can
//! pick one without the feature changing:
//! - [`fromref`]: `routes::<S>()` generic over the app state, needs `AuditState: FromRef<S>`.
//! - [`with_state`]: `router::<S>(state)` with the state already applied.
//! - [`extension`]: handlers read `Extension<AuditState>` inserted by an app layer.
//! - [`bundle`]: `router(pool) -> Router` that builds its own state and middleware, so the app
//!   never names [`AuditState`].

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{FromRef, State};
use axum::http::HeaderValue;
use axum::response::Response;
use axum::routing::get;

/// The recording service. Clones share one log: axum gives every request its own clone of the
/// state, and the users->audit bridges record into the same log the audit routes read.
#[derive(Clone, Debug, Default)]
pub struct AuditLog {
    entries: Arc<Mutex<Vec<String>>>,
}

impl AuditLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&self, entry: impl Into<String>) {
        self.entries.lock().unwrap().push(entry.into());
    }

    pub fn entries(&self) -> Vec<String> {
        self.entries.lock().unwrap().clone()
    }
}

#[derive(Debug)]
pub struct AuditError {
    pub sink: String,
}

impl fmt::Display for AuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "audit sink {} is unavailable", self.sink)
    }
}

impl std::error::Error for AuditError {}

/// Counts `AuditState` clones (measurement for check 1: how many times each composition style
/// clones a feature's state per request).
static STATE_CLONES: AtomicUsize = AtomicUsize::new(0);

/// The audit feature's own state type.
#[derive(Debug)]
pub struct AuditState {
    log: AuditLog,
    pool: db::Pool,
}

impl Clone for AuditState {
    fn clone(&self) -> Self {
        STATE_CLONES.fetch_add(1, Ordering::SeqCst);
        AuditState {
            log: self.log.clone(),
            pool: self.pool.clone(),
        }
    }
}

impl AuditState {
    pub fn new(pool: db::Pool, log: AuditLog) -> Self {
        AuditState { log, pool }
    }

    /// Async and fallible construction (check 5): stands in for verifying the audit table or
    /// connecting to an external sink. Sinks starting with `bad:` fail.
    pub async fn connect(pool: &db::Pool, sink: &str) -> Result<Self, AuditError> {
        tokio::time::sleep(db::CONNECT_DELAY).await;
        if sink.starts_with("bad:") {
            return Err(AuditError {
                sink: sink.to_owned(),
            });
        }
        Ok(AuditState::new(pool.clone(), AuditLog::new()))
    }

    pub fn log(&self) -> &AuditLog {
        &self.log
    }

    pub fn clone_count() -> usize {
        STATE_CLONES.load(Ordering::SeqCst)
    }
}

fn render_entries(state: &AuditState) -> String {
    state.log.entries().join("\n")
}

/// Style: routes generic over the app state `S`; the app provides `AuditState` via `FromRef`.
pub mod fromref {
    use super::*;

    pub fn routes<S>() -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
        AuditState: FromRef<S>,
    {
        Router::new().route("/audit", get(list))
    }

    pub async fn list(State(state): State<AuditState>) -> String {
        render_entries(&state)
    }
}

/// Style: the feature applies its own state. The result is generic over the parent's state, as
/// the axum docs recommend for routers that get merged or nested.
pub mod with_state {
    use super::*;

    pub fn router<S>(state: AuditState) -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
    {
        Router::new()
            .route("/audit", get(fromref::list))
            .with_state(state)
    }
}

/// Style: handlers read `Extension<AuditState>`; nothing at compile time ties the routes to the
/// layer that inserts it.
pub mod extension {
    use super::*;
    use axum::Extension;

    pub fn routes<S>() -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
    {
        Router::new().route("/audit", get(list))
    }

    async fn list(Extension(state): Extension<AuditState>) -> String {
        render_entries(&state)
    }
}

/// Style: self-contained feature. It builds its state from what the app passes in, adds its own
/// middleware, and returns `Router` (= `Router<()>`), so the app never names `AuditState`.
pub mod bundle {
    use super::*;
    use axum::middleware;

    pub fn router(pool: db::Pool) -> Router {
        router_with_log(pool, AuditLog::new())
    }

    /// Variant that records into a log created by someone else (needed as soon as another
    /// feature wants to record into the same log).
    pub fn router_with_log(pool: db::Pool, log: AuditLog) -> Router {
        Router::new()
            .route("/audit", get(fromref::list))
            .route("/audit/pool", get(pool_id))
            .layer(middleware::map_response(tag_response))
            .with_state(AuditState::new(pool, log))
    }

    /// Variant that opens its own pool from a url instead of receiving a shared one.
    pub fn router_from_url(url: &str) -> Router {
        router(db::Pool::open(url))
    }

    /// A conventional `/health` route, as many features would contribute.
    pub fn health_router() -> Router {
        Router::new().route("/health", get(|| async { "audit ok" }))
    }

    async fn pool_id(State(state): State<AuditState>) -> String {
        state.pool.id().to_string()
    }

    async fn tag_response(mut response: Response) -> Response {
        response
            .headers_mut()
            .insert("x-feature", HeaderValue::from_static("audit"));
        response
    }
}
