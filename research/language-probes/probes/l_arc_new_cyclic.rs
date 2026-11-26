//! `Arc::new_cyclic` (stable since 1.60) builds a parent that owns its children while each child
//! holds a `Weak` back-reference to the parent, without unsafe: the shape of `attach` (children
//! owned by and living exactly as long as their parent) when children need to reach the parent.
//! Dropping the last strong handle drops parent and children together.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::sync::{Arc, Weak};

struct Parent {
    name: &'static str,
    children: Vec<Child>,
}

struct Child {
    parent: Weak<Parent>,
}

impl Child {
    fn parent_name(&self) -> Option<&'static str> {
        self.parent.upgrade().map(|parent| parent.name)
    }
}

fn main() {
    let parent = Arc::new_cyclic(|weak: &Weak<Parent>| Parent {
        name: "app",
        children: vec![Child { parent: weak.clone() }, Child { parent: weak.clone() }],
    });
    let names: Vec<_> = parent.children.iter().map(Child::parent_name).collect();
    let (strong, weak) = (Arc::strong_count(&parent), Arc::weak_count(&parent));
    let weak_handle = Arc::downgrade(&parent);
    drop(parent);
    let gone = weak_handle.upgrade().is_none();
    assert_eq!(names, [Some("app"), Some("app")]);
    assert!(gone);
    println!("RESULT children reach parent: {names:?}; strong = {strong}, weak = {weak}; dropped together: {gone}");
}
