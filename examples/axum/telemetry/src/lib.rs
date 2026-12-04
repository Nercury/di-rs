//! Health and metrics.
//!
//! - In the [`Wrap`] phase, when every feature has added its routes and probes, this crate adds
//!   `GET /health`, which runs the app's [`Probe`]s, and `GET /metrics`, and wraps every route
//!   in a middleware that counts responses by status.
//! - Of every [`Op`]: a [`Timer`] child, and on [`Finished`] a count and the total time per
//!   action and outcome.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use app_core::{Finished, Op, Probe, Wrap};
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};

#[derive(Default)]
struct Counts {
    /// Responses by status.
    http: BTreeMap<u16, u64>,
    /// Operations by action and status: how many, and how long they took in all.
    ops: BTreeMap<(&'static str, u16), (u64, Duration)>,
}

#[derive(Clone, Default)]
struct Metrics(Arc<Mutex<Counts>>);

impl Metrics {
    fn lock(&self) -> MutexGuard<'_, Counts> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What this crate attaches to every operation.
pub struct Timer(Instant);

pub struct TelemetryPlugin;

impl di::Plugin for TelemetryPlugin {
    fn register(self, builder: &mut di::Builder) {
        let metrics = Metrics::default();
        let wrap = metrics.clone();
        builder.on_mut::<Wrap>(move |_, app, _| {
            let probes: Arc<[Probe]> = app.probes.clone().into();
            let routes = Router::new()
                .route("/health", get(health))
                .with_state(probes)
                .merge(
                    Router::new()
                        .route("/metrics", get(render))
                        .with_state(wrap.clone()),
                );
            app.router = std::mem::take(&mut app.router)
                .merge(routes)
                .layer(middleware::from_fn_with_state(wrap.clone(), count));
        });
        builder
            .attach(|_, _: &mut Op| Timer(Instant::now()))
            .on_mut::<Finished>(move |_, op, timer, outcome| {
                let mut counts = metrics.lock();
                let entry = counts
                    .ops
                    .entry((op.action, outcome.status.as_u16()))
                    .or_default();
                entry.0 += 1;
                entry.1 += timer.0.elapsed();
            });
    }
}

async fn count(State(metrics): State<Metrics>, request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    *metrics
        .lock()
        .http
        .entry(response.status().as_u16())
        .or_default() += 1;
    response
}

async fn health(State(probes): State<Arc<[Probe]>>) -> (StatusCode, Json<serde_json::Value>) {
    let mut report = serde_json::Map::new();
    let mut healthy = true;
    for probe in probes.iter() {
        let up = (probe.check)();
        healthy &= up;
        report.insert(probe.name.to_string(), up.into());
    }
    let status = if healthy {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, Json(report.into()))
}

/// One line per counter: `http{status="201"} 1` and
/// `op{action="account.create",status="200"} 1 0.000120s`.
async fn render(State(metrics): State<Metrics>) -> String {
    let counts = metrics.lock();
    let mut out = String::new();
    for (status, count) in &counts.http {
        let _ = writeln!(out, "http{{status=\"{status}\"}} {count}");
    }
    for ((action, status), (count, total)) in &counts.ops {
        let _ = writeln!(
            out,
            "op{{action=\"{action}\",status=\"{status}\"}} {count} {:.6}s",
            total.as_secs_f64()
        );
    }
    out
}
