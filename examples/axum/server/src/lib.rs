//! An axum service put together from feature crates with `di`.
//!
//! The crates of this workspace split the service the way a team would:
//!
//! - `app-core` defines the service ([`App`]) and a unit of work inside a request
//!   ([`app_core::Op`]), with their events. It knows no feature.
//! - `db` connects to the database (async, fallible) and adds a health probe of it.
//! - `auth` resolves the actor of every operation from its bearer token and denies anonymous
//!   writes.
//! - `audit` records every operation and its changes through a background writer, serves
//!   `GET /audit`, and flushes on shutdown.
//! - `telemetry` serves `GET /health` and `GET /metrics`, times every operation and counts every
//!   response, in a middleware that wraps the routes of all features.
//! - `accounts` serves `POST /accounts` and `GET /accounts/{id}`.
//! - This crate is the main crate: the only one that names every feature. [`build`] connects,
//!   adds each feature's plugin, locks the registry and creates the app; the binary serves it and
//!   shuts it down.
//!
//! What `di` does here: features add routes, probes and middleware to the app at startup
//! without the core knowing them, and keep what they run (the audit writer) as the app's child,
//! stopped on [`app_core::Shutdown`] and dropped with the app. Per request, a handler runs an
//! operation whose mods (auth, audit, telemetry) ride along with it and die when it ends.
//!
//! Run it with `cargo +stable run -p server` (from the workspace directory) and try:
//!
//! ```text
//! curl -i -X POST localhost:3000/accounts -H "authorization: Bearer alice-token" \
//!      -H "content-type: application/json" -d "{\"name\":\"Ann\",\"email\":\"ann@example.com\"}"
//! curl -i localhost:3000/accounts/1
//! curl -i localhost:3000/audit
//! curl -i localhost:3000/health
//! curl -i localhost:3000/metrics
//! ```
//!
//! `ADDR` sets the address (default `127.0.0.1:3000`), `DATABASE_URL` the database (default
//! `mem://accounts`; anything else fails at startup). Ctrl-C stops the server, flushes the
//! audit log and drops the app. `cargo +stable test` drives the service in-process.

use std::collections::HashMap;
use std::sync::Arc;

use accounts::AccountsPlugin;
use app_core::App;
use audit::{AuditLog, AuditPlugin};
use auth::AuthPlugin;
use axum::Router;
use db::{Db, DbError, DbPlugin};
use di::{Builder, Registry, Scope};
use telemetry::TelemetryPlugin;

pub struct Config {
    pub database_url: String,
    /// Bearer token and the actor it stands for.
    pub tokens: Vec<(String, String)>,
    /// Threads that run operations.
    pub workers: usize,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            database_url: "mem://accounts".to_string(),
            tokens: vec![
                ("alice-token".to_string(), "alice".to_string()),
                ("bob-token".to_string(), "bob".to_string()),
            ],
            workers: 2,
        }
    }
}

/// The service, ready to serve. It holds the app's scope, which is not `Send`: it stays on the
/// task that built it, and only the router goes to the server.
pub struct Server {
    pub router: Router,
    pub db: Db,
    pub audit: AuditLog,
    app: Scope<App>,
    registry: Arc<Registry>,
}

/// Connects to the database, adds every feature, locks the registry and creates the app.
///
/// Must run inside a Tokio runtime: the audit feature starts its writer when the app is
/// created.
pub async fn build(config: Config) -> Result<Server, DbError> {
    // Not a constructor: `accounts` needs the pool when it is added, and the probe of `db` too.
    // It runs before anything is registered.
    let db = db::connect(&config.database_url).await?;
    let audit = AuditLog::default();

    let mut builder = Builder::new();
    // The order in which plugins are added is the order in which the mods run and their hooks
    // are called.
    builder.add(AuthPlugin {
        tokens: config.tokens.into_iter().collect::<HashMap<_, _>>(),
    });
    builder.add(AuditPlugin { log: audit.clone() });
    builder.add(TelemetryPlugin);
    builder.add(DbPlugin { db: db.clone() });
    builder.add(AccountsPlugin { db: db.clone() });
    let registry = Arc::new(builder.build());

    let mut app = app_core::start(&registry, "accounts-service", config.workers);
    let router = app_core::router(registry.cx(), &mut app);
    Ok(Server {
        router,
        db,
        audit,
        app,
        registry,
    })
}

impl Server {
    /// Lets the features stop what they run, waits for them, and drops the app.
    pub async fn shutdown(mut self) {
        app_core::shutdown(self.registry.cx(), &mut self.app).await;
    }
}
