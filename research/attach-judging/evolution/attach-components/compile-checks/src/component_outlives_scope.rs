//! A reference to a component cannot outlive the scope that owns it. Control: the scope is
//! dropped after the last use of the reference.

use di::Registry;

struct Parent;
struct Child(u32);

fn probe(registry: &Registry) -> u32 {
    let scope = registry.create(Parent);
    let child = scope.get::<Child>();
    #[cfg(feature = "component_outlives_scope")]
    drop(scope);
    let value = child.map_or(0, |child| child.0);
    #[cfg(not(feature = "component_outlives_scope"))]
    drop(scope);
    value
}
