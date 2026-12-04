//! Drives the service in-process, through `tower::ServiceExt::oneshot`, without a socket.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use server::Config;
use tower::ServiceExt;

/// Sends one request and returns the status and the body, as JSON where it is JSON.
async fn send(
    router: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let request = match body {
        Some(body) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let body = serde_json::from_str(&text).unwrap_or(Value::String(text));
    (status, body)
}

fn ann() -> Option<Value> {
    Some(json!({ "name": "Ann", "email": "ann@example.com" }))
}

#[tokio::test]
async fn an_operation_is_authenticated_audited_and_timed_by_features_accounts_does_not_know() {
    let server = server::build(Config::default()).await.unwrap();
    let router = server.router.clone();
    let audit = server.audit.clone();

    let (status, account) = send(
        &router,
        Method::POST,
        "/accounts",
        Some("alice-token"),
        ann(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(account["id"], 1);
    let (status, account) = send(&router, Method::GET, "/accounts/1", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(account["email"], "ann@example.com");

    let (_, metrics) = send(&router, Method::GET, "/metrics", None, None).await;
    let metrics = metrics.as_str().unwrap();
    assert!(
        metrics.contains("op{action=\"account.create\",status=\"200\"} 1 "),
        "{metrics}"
    );
    assert!(
        metrics.contains("op{action=\"account.fetch\",status=\"200\"} 1 "),
        "{metrics}"
    );

    // The writer stores what is queued when the app shuts down.
    server.shutdown().await;
    let entries = audit.entries();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].actor.as_deref(), Some("alice"));
    assert_eq!(entries[0].action, "account.create");
    assert_eq!(entries[0].subject, "account/1");
    assert_eq!(entries[0].status, 200);
    assert_eq!(entries[0].changes, ["email=ann@example.com"]);
    assert_eq!(entries[1].actor, None);
    assert_eq!(entries[1].action, "account.fetch");
    assert!(entries[1].changes.is_empty());

    // The router outlives the app: the audit route still answers, from the same log.
    let (status, listed) = send(&router, Method::GET, "/audit", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn an_anonymous_write_is_denied_before_its_work_and_still_audited() {
    let server = server::build(Config::default()).await.unwrap();
    let router = server.router.clone();
    let audit = server.audit.clone();

    let (status, body) = send(&router, Method::POST, "/accounts", None, ann()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "a write needs a known bearer token");
    let (status, _) = send(&router, Method::POST, "/accounts", Some("stolen"), ann()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // The work did not run.
    let (status, _) = send(&router, Method::GET, "/accounts/1", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    server.shutdown().await;
    let statuses: Vec<u16> = audit.entries().iter().map(|entry| entry.status).collect();
    assert_eq!(statuses, [401, 401, 404]);
}

#[tokio::test]
async fn a_failed_operation_is_audited_with_its_status() {
    let server = server::build(Config::default()).await.unwrap();
    let router = server.router.clone();
    let audit = server.audit.clone();

    send(
        &router,
        Method::POST,
        "/accounts",
        Some("alice-token"),
        ann(),
    )
    .await;
    let (status, _) = send(&router, Method::POST, "/accounts", Some("bob-token"), ann()).await;
    assert_eq!(status, StatusCode::CONFLICT);

    server.shutdown().await;
    let entries = audit.entries();
    assert_eq!(entries[1].actor.as_deref(), Some("bob"));
    assert_eq!(entries[1].status, 409);
    // The change was recorded by the work only when it succeeded.
    assert!(entries[1].changes.is_empty());
}

#[tokio::test]
async fn health_reports_the_probe_the_db_feature_added() {
    let server = server::build(Config::default()).await.unwrap();
    let router = server.router.clone();

    let (status, body) = send(&router, Method::GET, "/health", None, None).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "db": true })));

    server.db.set_up(false);
    let (status, body) = send(&router, Method::GET, "/health", None, None).await;
    assert_eq!(
        (status, body),
        (StatusCode::SERVICE_UNAVAILABLE, json!({ "db": false }))
    );
    let (status, _) = send(
        &router,
        Method::POST,
        "/accounts",
        Some("alice-token"),
        ann(),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    server.shutdown().await;
}

#[tokio::test]
async fn the_middleware_wraps_routes_of_features_registered_before_and_after_it() {
    let server = server::build(Config::default()).await.unwrap();
    let router = server.router.clone();

    // `audit` is registered before `telemetry`, `accounts` after it.
    send(&router, Method::GET, "/audit", None, None).await;
    send(&router, Method::GET, "/accounts/7", None, None).await;
    send(
        &router,
        Method::POST,
        "/accounts",
        Some("alice-token"),
        ann(),
    )
    .await;

    let (_, metrics) = send(&router, Method::GET, "/metrics", None, None).await;
    let metrics = metrics.as_str().unwrap();
    assert!(metrics.contains("http{status=\"200\"} 1\n"), "{metrics}");
    assert!(metrics.contains("http{status=\"201\"} 1\n"), "{metrics}");
    assert!(metrics.contains("http{status=\"404\"} 1\n"), "{metrics}");
    server.shutdown().await;
}

#[tokio::test]
async fn startup_fails_before_anything_is_registered_when_the_database_is_unreachable() {
    let config = Config {
        database_url: "postgres://nowhere".to_string(),
        ..Config::default()
    };
    let error = server::build(config).await.err().expect("no database");
    assert_eq!(
        error,
        db::DbError::Unreachable("postgres://nowhere".to_string())
    );
}

#[tokio::test]
async fn the_core_serves_whatever_set_of_features_the_main_crate_registers() {
    // Accounts alone: no auth denies anonymous writes, nobody audits, no health route.
    let db = db::connect("mem://bare").await.unwrap();
    let mut builder = di::Builder::new();
    builder.add(accounts::AccountsPlugin { db });
    let registry = Arc::new(builder.build());
    let mut app = app_core::start(&registry, "bare", 1);
    let router = app_core::router(registry.cx(), &mut app);

    let (status, _) = send(&router, Method::POST, "/accounts", None, ann()).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = send(&router, Method::GET, "/health", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    app_core::shutdown(registry.cx(), &mut app).await;
}
