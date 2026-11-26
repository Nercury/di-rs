//! Links relay-unref, which lists feature A in its Cargo.toml but never names it.
fn main() {
    let _ = relay_unref::relay();
    kernel::report("relay_unref", "main");
}

#[cfg(test)]
mod tests {
    #[test]
    fn report() {
        let _ = relay_unref::relay();
        kernel::report("relay_unref", "unit-test");
    }
}
