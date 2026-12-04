//! A constructor that may fail returns a `Result`, and `attach` would keep the `Result` as the
//! child: an `Err` would ride along and the parent would be created anyway. Control: the
//! constructor is registered with `try_attach`. Rejected: it is passed to `attach`, where the
//! child type fits two kinds of `di::Child` and the compiler cannot choose.

use std::fmt;

use di::{Builder, Plugin};

pub struct Window;

pub struct Connection;

#[derive(Debug)]
pub struct Offline;

impl fmt::Display for Offline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("offline")
    }
}

impl std::error::Error for Offline {}

fn open(url: &str) -> Result<Connection, Offline> {
    if url.is_empty() { Err(Offline) } else { Ok(Connection) }
}

pub struct DbPlugin;

impl Plugin for DbPlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "attach_returns_result"))]
        builder.try_attach(|_, _: &mut Window| open("db://local"));
        #[cfg(feature = "attach_returns_result")]
        builder.attach(|_, _: &mut Window| open("db://local"));
    }
}
