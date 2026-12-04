//! Opens a database connection for every window. A constructor cannot fail under this di: the
//! window gets a `Db` child that holds the outcome, and the window opens either way. The crate
//! that opens windows never learns that a connection failed.

#![forbid(unsafe_code)]

use std::fmt::{self, Write};

use editor_core::{Render, Window};

#[derive(Debug)]
pub struct DbError {
    pub url: String,
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot connect to `{}`", self.url)
    }
}

impl std::error::Error for DbError {}

pub struct Connection {
    pub url: String,
}

impl Connection {
    /// Succeeds for a `db://` address.
    pub fn open(url: &str) -> Result<Connection, DbError> {
        if url.starts_with("db://") {
            Ok(Connection { url: url.to_string() })
        } else {
            Err(DbError { url: url.to_string() })
        }
    }
}

/// The connection of a window, or why there is none.
pub struct Db(pub Result<Connection, DbError>);

#[track_caller]
pub fn register(builder: &mut di::Builder, url: String) {
    builder
        .attach(move |_, _: &mut Window| Db(Connection::open(&url)))
        .on::<Render>(|_, _, db, render| match &db.0 {
            Ok(connection) => {
                let _ = write!(render.out, " db[{}]", connection.url);
            }
            Err(_) => render.out.push_str(" db[offline]"),
        });
}
