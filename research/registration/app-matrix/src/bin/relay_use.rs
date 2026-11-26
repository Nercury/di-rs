//! Links relay-use, which names feature A with underscore imports.
fn main() {
    let _ = relay_use::relay();
    kernel::report("relay_use", "main");
}

#[cfg(test)]
mod tests {
    #[test]
    fn report() {
        let _ = relay_use::relay();
        kernel::report("relay_use", "unit-test");
    }
}
