//! Rejected: a mod of `Node` that creates a `Node` only while a counter is above zero, and hides
//! the created scope behind `Box<dyn Any>`. The child type is finite and the recursion would end
//! at run time, but the bound "the registry can create `Node`" still depends on itself.
//! Control: the same mod creates a `Leaf`.

use std::any::Any;

use di::{Create, Mod};

struct Node(u32);
struct Leaf(#[allow(dead_code)] u32);

#[cfg(not(feature = "control"))]
type Inner = Node;
#[cfg(feature = "control")]
type Inner = Leaf;

struct Nest;

impl<C, I> Mod<Node, C, I> for Nest
where
    C: Create<Inner, I>,
    C::Children: 'static,
{
    type Child = Option<Box<dyn Any>>;

    fn attach(&self, node: &mut Node, cx: &C) -> Self::Child {
        if node.0 == 0 {
            return None;
        }
        #[cfg(not(feature = "control"))]
        let inner = Node(node.0 - 1);
        #[cfg(feature = "control")]
        let inner = Leaf(node.0 - 1);
        Some(Box::new(cx.create(inner)))
    }
}

fn main() {
    let registry =
        di::Registry::new().with(di::parent::<Node>()).with(di::parent::<Leaf>()).with(di::attach::<Node, _>(Nest));
    let node = registry.create(Node(3));
    drop(node);
}
