//! The error of a constructor that may fail is a `std::error::Error + Send + Sync`, so that a
//! failed create can return it inside a `di::Error`. Control: an error type of the mod's own.
//! Rejected: a `String`, which is not an error type.

use std::fmt;

use di::{Builder, Plugin};

pub struct Window;

#[derive(Debug)]
pub struct Offline;

impl fmt::Display for Offline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("offline")
    }
}

impl std::error::Error for Offline {}

pub struct DbPlugin;

impl Plugin for DbPlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "try_attach_string_error"))]
        builder.try_attach(|_, _: &mut Window| Err::<u8, Offline>(Offline));
        #[cfg(feature = "try_attach_string_error")]
        builder.try_attach(|_, _: &mut Window| Err::<u8, String>("offline".to_string()));
    }
}
