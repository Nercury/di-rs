//! Runtime checks, one module per question. Each `run` prints `RESULT check<N>.<case>: ...`.

pub mod check1_send_sync;
pub mod check2_double_bridge;
pub mod check3_bridge_lifetime;
pub mod check4_reentrancy;
pub mod check5_panics;
pub mod check6_more;

/// Check names accepted by the `defects` binary, in the order `all` runs them.
pub const ALL: [(&str, fn()); 6] = [
    ("check1", check1_send_sync::run),
    ("check2", check2_double_bridge::run),
    ("check3", check3_bridge_lifetime::run),
    ("check4", check4_reentrancy::run),
    ("check5", check5_panics::run),
    ("check6", check6_more::run),
];
