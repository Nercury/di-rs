//! Feature A is named only by underscore imports; none of its items are used.
use feature_a_inventory as _;
use feature_a_linkme as _;

fn main() {
    kernel::report("use_as", "main");
}

#[cfg(test)]
mod tests {
    #[test]
    fn report() {
        kernel::report("use_as", "unit-test");
    }
}
