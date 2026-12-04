//! While the parent and a component are borrowed out of a scope, the scope cannot emit: a hook
//! would get a second `&mut` to both. Control: the emit comes after the last use of the borrows.

use di::Registry;

struct Parent(u32);
struct Child(u32);
struct Event;

fn probe(registry: &Registry) {
    let mut scope = registry.create(Parent(0));
    let (parent, mut components) = scope.parts();
    let Some(child) = components.get_mut::<Child>() else { return };
    #[cfg(feature = "emit_while_borrowed")]
    scope.emit(&mut Event);
    parent.0 += 1;
    child.0 += 1;
    #[cfg(not(feature = "emit_while_borrowed"))]
    scope.emit(&mut Event);
}
