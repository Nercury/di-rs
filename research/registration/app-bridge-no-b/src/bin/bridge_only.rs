//! Only bridge-ab is linked.
use bridge_ab as _;

fn main() {
    kernel::auto::boot_and_report("bridge_only");
}
