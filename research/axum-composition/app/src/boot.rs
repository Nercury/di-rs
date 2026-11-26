//! Check 5: where async and fallible state construction happens.
//!
//! Building a router (`Router::new`, `route`, `merge`, `nest`, `with_state`) is synchronous and
//! returns `Self`: it takes state values, not futures or `Result`s, and reports conflicts by
//! panicking. Every async or fallible constructor therefore runs before the router exists, in
//! an order the app author writes by hand. The functions below are four ways to do that.

use std::fmt;
use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRef, State};
use axum::http::StatusCode;
use axum::routing::get;
use tokio::sync::OnceCell;

pub struct BootConfig {
    pub db_url: String,
    /// `None` means the app runs without audit.
    pub audit_sink: Option<String>,
}

/// Each feature has its own error type, so the app needs a type that unifies them.
#[derive(Debug)]
pub enum BootError {
    Db(db::ConnectError),
    Users(users::UsersError),
    Audit(audit::AuditError),
}

impl fmt::Display for BootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BootError::Db(err) => write!(f, "db: {err}"),
            BootError::Users(err) => write!(f, "users: {err}"),
            BootError::Audit(err) => write!(f, "audit: {err}"),
        }
    }
}

impl std::error::Error for BootError {}

impl From<db::ConnectError> for BootError {
    fn from(err: db::ConnectError) -> Self {
        BootError::Db(err)
    }
}

impl From<users::UsersError> for BootError {
    fn from(err: users::UsersError) -> Self {
        BootError::Users(err)
    }
}

impl From<audit::AuditError> for BootError {
    fn from(err: audit::AuditError) -> Self {
        BootError::Audit(err)
    }
}

#[derive(Clone, FromRef)]
struct AppState {
    users: users::UsersState,
    audit: Option<audit::AuditLog>,
}

/// The synchronous part: turns already-constructed states into a router (bridge approach B,
/// so an absent audit is representable).
fn compose(users: users::UsersState, audit: Option<audit::AuditState>) -> Router {
    let state = AppState {
        users,
        audit: audit.as_ref().map(|a| a.log().clone()),
    };
    let mut router = Router::new().merge(users_optional_audit::routes());
    if let Some(audit) = audit {
        router = router.merge(audit::with_state::router(audit));
    }
    router.with_state(state)
}

/// One `.await?` per constructor, in dependency order.
pub async fn build_sequential(cfg: &BootConfig) -> Result<Router, BootError> {
    let pool = db::Pool::connect(&cfg.db_url).await?;
    let users = users::UsersState::connect(&pool).await?;
    let audit = match &cfg.audit_sink {
        Some(sink) => Some(audit::AuditState::connect(&pool, sink).await?),
        None => None,
    };
    Ok(compose(users, audit))
}

/// Constructors that only depend on the pool run concurrently. The app author has to know
/// which constructors are independent; nothing derives that from the features.
pub async fn build_concurrent(cfg: &BootConfig) -> Result<Router, BootError> {
    let pool = db::Pool::connect(&cfg.db_url).await?;
    let users = async { Ok::<_, BootError>(users::UsersState::connect(&pool).await?) };
    let audit = async {
        match &cfg.audit_sink {
            Some(sink) => Ok(Some(audit::AuditState::connect(&pool, sink).await?)),
            None => Ok(None),
        }
    };
    let (users, audit) = tokio::try_join!(users, audit)?;
    Ok(compose(users, audit))
}

/// An audit failure is reported and the app starts without audit.
pub async fn build_degrading(cfg: &BootConfig) -> Result<(Router, Option<String>), BootError> {
    let pool = db::Pool::connect(&cfg.db_url).await?;
    let users = users::UsersState::connect(&pool).await?;
    let (audit, warning) = match &cfg.audit_sink {
        Some(sink) => match audit::AuditState::connect(&pool, sink).await {
            Ok(audit) => (Some(audit), None),
            Err(err) => (None, Some(err.to_string())),
        },
        None => (None, None),
    };
    Ok((compose(users, audit), warning))
}

/// Lazy construction: the router is built without touching the audit sink and the first
/// request connects. Failures move from startup to request time.
#[derive(Clone)]
pub struct LazyAudit {
    pool: db::Pool,
    sink: String,
    cell: Arc<OnceCell<audit::AuditState>>,
}

pub fn build_lazy(pool: db::Pool, sink: &str) -> Router {
    let lazy = LazyAudit {
        pool,
        sink: sink.to_owned(),
        cell: Arc::new(OnceCell::new()),
    };
    Router::new()
        .route("/audit", get(lazy_list))
        .with_state(lazy)
}

async fn lazy_list(State(lazy): State<LazyAudit>) -> Result<String, (StatusCode, String)> {
    let audit = lazy
        .cell
        .get_or_try_init(|| audit::AuditState::connect(&lazy.pool, &lazy.sink))
        .await
        .map_err(|err| (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
    Ok(audit.log().entries().join("\n"))
}
