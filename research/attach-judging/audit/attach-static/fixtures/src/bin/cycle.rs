//! Rejected: a mod of `Node` that creates a `Node` through the registry (a constructor cycle).
//! Control: the same mod creates a `Leaf` instead.

use di::{Create, Mod, Scope};

struct Node;
struct Leaf;

#[cfg(not(feature = "control"))]
type Inner = Node;
#[cfg(feature = "control")]
type Inner = Leaf;

fn inner() -> Inner {
    #[cfg(not(feature = "control"))]
    return Node;
    #[cfg(feature = "control")]
    return Leaf;
}

struct Nest;

impl<C, I> Mod<Node, C, I> for Nest
where
    C: Create<Inner, I>,
{
    type Child = Scope<Inner, C::Children>;

    fn attach(&self, _node: &mut Node, cx: &C) -> Self::Child {
        cx.create(inner())
    }
}

fn main() {
    let registry =
        di::Registry::new().with(di::parent::<Node>()).with(di::parent::<Leaf>()).with(di::attach::<Node, _>(Nest));
    let node = registry.create(Node);
    drop(node);
}
