//! Features A and B plus bridge-ab are linked: the bridge should activate.
use bridge_ab as _;
use feature_a as _;
use feature_b as _;

fn main() {
    kernel::auto::boot_and_report("full");
}
