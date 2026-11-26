//! Feature A is named only by `extern crate` items (still accepted in edition 2024).
extern crate feature_a_inventory;
extern crate feature_a_linkme;

fn main() {
    kernel::report("extern_crate", "main");
}

#[cfg(test)]
mod tests {
    #[test]
    fn report() {
        kernel::report("extern_crate", "unit-test");
    }
}
