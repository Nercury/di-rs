//! Accounts: `POST /accounts` and `GET /accounts/{id}`.
//!
//! A pure patch of the [`App`]: it merges its routes and keeps nothing. Each request runs one
//! [`Op`] through [`Core::run`]; what other features do with operations (resolve the actor,
//! deny, audit, time) this crate does not know.

use app_core::{Access, App, Core, Op, OpError};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use db::{Account, Db, DbError};
use serde::Deserialize;

#[derive(Clone)]
struct Accounts {
    core: Core,
    db: Db,
}

#[derive(Deserialize)]
pub struct NewAccount {
    pub name: String,
    pub email: String,
}

/// Adds the accounts routes to the app; `db` is where accounts are kept.
pub struct AccountsPlugin {
    pub db: Db,
}

impl di::Plugin for AccountsPlugin {
    fn register(self, builder: &mut di::Builder) {
        let AccountsPlugin { db } = self;
        builder.attach(move |_, app: &mut App| {
            let state = Accounts {
                core: app.core.clone(),
                db: db.clone(),
            };
            let routes = Router::new()
                .route("/accounts", post(create))
                .route("/accounts/{id}", get(fetch))
                .with_state(state);
            app.router = std::mem::take(&mut app.router).merge(routes);
        });
    }
}

async fn create(
    State(accounts): State<Accounts>,
    headers: HeaderMap,
    Json(new): Json<NewAccount>,
) -> Result<(StatusCode, Json<Account>), OpError> {
    let db = accounts.db;
    let op = Op::new("account.create", Access::Write, &new.email, headers);
    let account = accounts
        .core
        .run(op, async move |cx, op| {
            // The operation's scope is held across this `.await`.
            let account = db
                .insert_account(&new.name, &new.email)
                .await
                .map_err(db_error)?;
            op.subject = format!("account/{}", account.id);
            app_core::changed(cx, op, format!("email={}", account.email));
            Ok(account)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(account)))
}

async fn fetch(
    State(accounts): State<Accounts>,
    Path(id): Path<u64>,
    headers: HeaderMap,
) -> Result<Json<Account>, OpError> {
    let db = accounts.db;
    let op = Op::new(
        "account.fetch",
        Access::Read,
        format!("account/{id}"),
        headers,
    );
    let account = accounts
        .core
        .run(op, async move |_, _| {
            db.account(id)
                .await
                .map_err(db_error)?
                .ok_or_else(|| OpError::new(StatusCode::NOT_FOUND, "no such account"))
        })
        .await?;
    Ok(Json(account))
}

fn db_error(error: DbError) -> OpError {
    let status = match error {
        DbError::Duplicate => StatusCode::CONFLICT,
        DbError::Down | DbError::Unreachable(_) => StatusCode::SERVICE_UNAVAILABLE,
    };
    OpError::new(status, error.to_string())
}
