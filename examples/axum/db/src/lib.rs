//! A database, in memory, with the shape of a connection pool: connecting is async and can fail,
//! queries are async, and the handle is a cheap `Clone + Send + Sync` value that every feature
//! that needs it is given.
//!
//! Connecting is not a mod. Other features need the pool when they are added (`accounts` keeps
//! it in its routes' state), and a mod cannot read the child of another mod, so the main crate
//! connects first and hands the pool to the plugins that need it. The mod of this crate only adds
//! a health probe of the pool to the app.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use app_core::{App, Probe};
use serde::Serialize;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct Db(Arc<Inner>);

struct Inner {
    accounts: RwLock<Vec<Account>>,
    up: AtomicBool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Account {
    pub id: u64,
    pub name: String,
    pub email: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DbError {
    /// The URL names no database this crate can open.
    Unreachable(String),
    /// The pool is not connected; see [`Db::set_up`].
    Down,
    Duplicate,
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbError::Unreachable(url) => {
                write!(f, "cannot connect to {url:?}: only mem:// URLs exist")
            }
            DbError::Down => f.write_str("the database is down"),
            DbError::Duplicate => f.write_str("already exists"),
        }
    }
}

impl std::error::Error for DbError {}

/// Opens the database at `url`. Only `mem://` URLs exist.
pub async fn connect(url: &str) -> Result<Db, DbError> {
    // A real pool waits for its first connection here.
    tokio::task::yield_now().await;
    if !url.starts_with("mem://") {
        return Err(DbError::Unreachable(url.to_string()));
    }
    Ok(Db(Arc::new(Inner {
        accounts: RwLock::new(Vec::new()),
        up: AtomicBool::new(true),
    })))
}

impl Db {
    pub async fn insert_account(&self, name: &str, email: &str) -> Result<Account, DbError> {
        self.check()?;
        let mut accounts = self.0.accounts.write().await;
        if accounts.iter().any(|account| account.email == email) {
            return Err(DbError::Duplicate);
        }
        let account = Account {
            id: accounts.len() as u64 + 1,
            name: name.to_string(),
            email: email.to_string(),
        };
        accounts.push(account.clone());
        Ok(account)
    }

    pub async fn account(&self, id: u64) -> Result<Option<Account>, DbError> {
        self.check()?;
        let accounts = self.0.accounts.read().await;
        Ok(accounts.iter().find(|account| account.id == id).cloned())
    }

    pub fn is_up(&self) -> bool {
        self.0.up.load(Ordering::Relaxed)
    }

    /// Takes the database down or brings it back, to see what the service does without it.
    pub fn set_up(&self, up: bool) {
        self.0.up.store(up, Ordering::Relaxed);
    }

    fn check(&self) -> Result<(), DbError> {
        if self.is_up() {
            Ok(())
        } else {
            Err(DbError::Down)
        }
    }
}

/// Adds a probe of `db` to the app's health.
pub struct DbPlugin {
    pub db: Db,
}

impl di::Plugin for DbPlugin {
    fn register(self, builder: &mut di::Builder) {
        let DbPlugin { db } = self;
        builder.attach(move |_, app: &mut App| {
            let db = db.clone();
            app.probes.push(Probe::new("db", move || db.is_up()));
        });
    }
}
