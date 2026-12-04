//! An async constructor that may fail is registered with `try_attach_async`; `attach_async`
//! would keep its `Result` as the child. Control: `try_attach_async`. Rejected: the same async
//! closure passed to `attach_async`.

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

async fn connect() -> Result<Connection, Offline> {
    Ok(Connection)
}

pub struct DbPlugin;

impl Plugin for DbPlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "attach_async_returns_result"))]
        builder.try_attach_async(async |_, _: &mut Window| connect().await);
        #[cfg(feature = "attach_async_returns_result")]
        builder.attach_async(async |_, _: &mut Window| connect().await);
    }
}
