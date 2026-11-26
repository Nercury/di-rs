//! Features A and B without the bridge: both work, nothing integrates them.
use feature_a as _;
use feature_b as _;

fn main() {
    kernel::auto::boot_and_report("a_and_b");
}
