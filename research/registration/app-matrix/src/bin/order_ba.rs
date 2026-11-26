//! Features A and B both linked; B is named first in the source.
// Separate groups so rustfmt's import sorting cannot change the order under test.
use feature_b_inventory as _;
use feature_b_linkme as _;

use feature_a_inventory as _;
use feature_a_linkme as _;

fn main() {
    kernel::report_order("order_ba");
}
