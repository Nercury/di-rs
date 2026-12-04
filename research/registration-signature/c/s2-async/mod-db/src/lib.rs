//! Opens a database connection for every window. When the connection fails, so does the create
//! of the window.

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

pub struct DbPlugin {
    pub url: String,
}

impl di::Plugin for DbPlugin {
    fn register(self, builder: &mut di::Builder) {
        let DbPlugin { url } = self;
        builder
            .try_attach(move |_, _: &mut Window| Connection::open(&url))
            .on::<Render>(|_, _, connection, render| {
                let _ = write!(render.out, " db[{}]", connection.url);
            });
    }
}
