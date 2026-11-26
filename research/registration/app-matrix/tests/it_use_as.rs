//! Integration test crate that names feature A with underscore imports.
use feature_a_inventory as _;
use feature_a_linkme as _;

#[test]
fn report() {
    kernel::report("it_use_as", "integration-test");
}
