//! Route (b): collects the descriptors of direct dependencies and writes `wiring.rs`.

// b-buildtool is a build-dependency with `links`; whether its descriptor shows up among this
// script's DEP_* variables is one of the checks.
use b_buildtool as _;

fn main() {
    b_wiring::generate();
}
