//! Control: an ordinary function call into feature A.
fn main() {
    let _ = (feature_a_linkme::marker(), feature_a_inventory::marker());
    kernel::report("call", "main");
}

#[cfg(test)]
mod tests {
    #[test]
    fn report() {
        let _ = (feature_a_linkme::marker(), feature_a_inventory::marker());
        kernel::report("call", "unit-test");
    }
}
