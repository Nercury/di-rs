//! Binary-size probes for check 6 (see `src/bin`). Every binary prints the
//! same page, so the runner can confirm the variants are comparable before
//! comparing their sizes:
//!
//! * `sz_baseline`: no template engine.
//! * `sz_minijinja`: minijinja rendering one template with the fragments
//!   written inline (the minimal minijinja binary).
//! * `sz_hooks_linked`: hooks-core, features registered through linkme.
//! * `sz_hooks_explicit`: hooks-core, features registered explicitly.
#![forbid(unsafe_code)]
