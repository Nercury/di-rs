//! The composition options compared in check 1, and the self-contained styles of check 3
//! (`bundle`, `bundle_bridged`).
//!
//! Each module builds the same app (users + audit sharing one pool) in one style. Lines the
//! app author writes because of a feature end with a `glue:<feature>` marker comment; lines
//! that exist once per app regardless of the number of features are marked `glue:shared`.
//! [`crate::glue::count`] counts them from the module source, so the reported numbers come from
//! the code that actually runs.

// rustfmt would move a marker comment that follows `{` onto its own line, so the measured
// modules keep the layout they are written in.
#[rustfmt::skip]
pub mod bundle;
#[rustfmt::skip]
pub mod bundle_bridged;
#[rustfmt::skip]
pub mod extension;
#[rustfmt::skip]
pub mod fromref_arc;
#[rustfmt::skip]
pub mod fromref_derive;
#[rustfmt::skip]
pub mod fromref_manual;
#[rustfmt::skip]
pub mod with_state;

use axum::Router;

/// A composition style: its name, the function that builds the app, and its source text.
pub struct Style {
    pub name: &'static str,
    pub build: fn(db::Pool) -> Router,
    pub source: &'static str,
}

pub const STYLES: [Style; 6] = [
    Style {
        name: "fromref_derive",
        build: fromref_derive::app,
        source: include_str!("fromref_derive.rs"),
    },
    Style {
        name: "fromref_manual",
        build: fromref_manual::app,
        source: include_str!("fromref_manual.rs"),
    },
    Style {
        name: "fromref_arc",
        build: fromref_arc::app,
        source: include_str!("fromref_arc.rs"),
    },
    Style {
        name: "with_state",
        build: with_state::app,
        source: include_str!("with_state.rs"),
    },
    Style {
        name: "extension",
        build: extension::app,
        source: include_str!("extension.rs"),
    },
    Style {
        name: "bundle",
        build: bundle::app,
        source: include_str!("bundle.rs"),
    },
];
