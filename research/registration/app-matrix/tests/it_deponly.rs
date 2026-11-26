//! Integration test crate that never names feature A (the package's deps are available to it).
#[test]
fn report() {
    kernel::report("it_deponly", "integration-test");
}
