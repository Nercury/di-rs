//! A parent type is looked up by `TypeId`, so it must be `'static`: a value that borrows a local
//! cannot be a parent. Control: an owned copy of the same value.

use di::Registry;

fn probe(registry: &Registry) -> usize {
    let text = String::from("local");
    #[cfg(not(feature = "borrowed_parent"))]
    let scope = registry.create(text.clone());
    #[cfg(feature = "borrowed_parent")]
    let scope = registry.create(text.as_str());
    scope.len()
}
