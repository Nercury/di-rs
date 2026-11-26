//! Must not compile (cargo's lint): naive-control plus an unnamed build-dependency. The
//! generated lines cover normal dependencies only; the lint checks build-dependencies
//! against build.rs, so an app's build script must name its own (app-toml does).
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("lint-build-probe");
}
