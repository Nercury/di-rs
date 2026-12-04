//! Compiled sketches for two of the axes this step does not build: several parents (`join`) and
//! cross-thread use (`threads`). They use `di` as it is and are not used by the scenario, the
//! checks or the measurements. Each module's docs say what its sketch shows and what it leaves
//! out.
//!
//! Run: `cargo +stable test -p sketches`

#![forbid(unsafe_code)]

pub mod join;
pub mod threads;
