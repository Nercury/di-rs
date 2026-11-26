//! The users->audit bridge approaches compared in check 4. Each module builds an app in which
//! `POST /users` records `user.created <name>` into the audit log when audit is present, and
//! `GET /audit` lists the log when audit is present.

pub mod dyn_trait;
pub mod feature;
pub mod generic;
pub mod option;
