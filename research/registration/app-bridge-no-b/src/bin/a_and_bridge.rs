//! bridge-ab is linked, feature B is absent from the dependency graph.
use bridge_ab as _;
use feature_a as _;

fn main() {
    kernel::auto::boot_and_report("a_and_bridge");
}
