//! Tests of the parts no public call reaches directly: the chain of children on its own, at a
//! length no registry would give it, what the identity hasher assumes about `TypeId`, and what
//! tells a scope by its type name.

use std::cell::RefCell;
use std::hash::Hash;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use super::*;

/// Appends children the way `Cx::create` does: through a cursor on the last link.
fn chain_of<C: 'static>(children: impl IntoIterator<Item = C>) -> Chain {
    let mut chain = Chain { oldest: None };
    let mut tail = &mut chain.oldest;
    for value in children {
        tail = &mut tail.insert(Box::new(Node { next: None, value })).next;
    }
    chain
}

struct Noisy(&'static str, Rc<RefCell<Vec<&'static str>>>);

impl Drop for Noisy {
    fn drop(&mut self) {
        self.1.borrow_mut().push(self.0);
    }
}

#[test]
fn a_long_chain_drops_without_recursing() {
    // Drop glue, one stack frame per node, overflows this stack at a few hundred nodes.
    let small_stack = std::thread::Builder::new().stack_size(64 * 1024);
    let thread = small_stack.spawn(|| {
        let chain = chain_of(0..1_000_000u64);
        assert_eq!(chain.len(), 1_000_000);
        drop(chain);
    });
    thread
        .expect("the thread starts")
        .join()
        .expect("the chain drops");
}

#[test]
fn a_chain_keeps_its_children_oldest_first_and_drops_them_newest_first() {
    let dropped = Rc::new(RefCell::new(Vec::new()));
    let chain = chain_of(["first", "second", "third"].map(|name| Noisy(name, dropped.clone())));
    let oldest = chain
        .oldest
        .as_ref()
        .and_then(|node| node.value.downcast_ref::<Noisy>());
    assert_eq!(oldest.map(|noisy| noisy.0), Some("first"));
    drop(chain);
    assert_eq!(*dropped.borrow(), ["third", "second", "first"]);
}

#[test]
fn when_a_child_panics_in_its_drop_the_older_children_still_drop_in_order() {
    struct Bomb(Noisy);
    impl Drop for Bomb {
        fn drop(&mut self) {
            panic!("{} panicked while it was dropped", self.0.0);
        }
    }

    let dropped = Rc::new(RefCell::new(Vec::new()));
    let noisy = |name| Noisy(name, dropped.clone());
    let mut chain = Chain { oldest: None };
    let mut tail = &mut chain.oldest;
    tail = &mut tail
        .insert(Box::new(Node {
            next: None,
            value: noisy("first"),
        }))
        .next;
    tail = &mut tail
        .insert(Box::new(Node {
            next: None,
            value: noisy("second"),
        }))
        .next;
    tail = &mut tail
        .insert(Box::new(Node {
            next: None,
            value: Bomb(noisy("third")),
        }))
        .next;
    *tail = Some(Box::new(Node {
        next: None,
        value: noisy("fourth"),
    }));
    assert!(catch_unwind(AssertUnwindSafe(|| drop(chain))).is_err());
    // The field of the child that panicked is dropped by the unwind, before the older children.
    assert_eq!(*dropped.borrow(), ["fourth", "third", "second", "first"]);
}

#[test]
fn a_type_id_reaches_the_hasher_as_one_u64() {
    /// Counts the calls a key makes.
    #[derive(Default)]
    struct Calls {
        words: u32,
        others: u32,
    }
    impl Hasher for Calls {
        fn write_u64(&mut self, _: u64) {
            self.words += 1;
        }
        fn write(&mut self, _: &[u8]) {
            self.others += 1;
        }
        fn finish(&self) -> u64 {
            0
        }
    }

    let mut calls = Calls::default();
    TypeId::of::<Mods<String>>().hash(&mut calls);
    assert_eq!(
        (calls.words, calls.others),
        (1, 0),
        "IdHasher keeps one u64 and expects to get exactly one"
    );
}

// The docs state the sizes of a 64-bit target; a link is two pointers.
#[cfg(target_pointer_width = "64")]
#[test]
fn the_sizes_the_docs_state() {
    assert_eq!(size_of::<Link>(), 16);
    assert_eq!(size_of::<Scope<()>>(), 16);
    assert_eq!(size_of::<Scope<u64>>(), 24);
    // The link is aligned to 8 bytes. A scope is rounded up to that, or to what the parent
    // asks for if that is more.
    #[repr(align(32))]
    struct Wide(#[allow(dead_code)] u8);
    assert_eq!(size_of::<Scope<u8>>(), 24);
    assert_eq!(size_of::<Scope<u32>>(), 24);
    assert_eq!(size_of::<Scope<[u8; 9]>>(), 32);
    assert_eq!(size_of::<Scope<[u8; 48]>>(), 64);
    assert_eq!(size_of::<Scope<Wide>>(), 64);
    assert_eq!(size_of::<Node<u64>>(), 24);
    assert_eq!(size_of::<Node<()>>(), 16);
    assert_eq!(size_of::<Cx<'_>>(), 16);
}

#[test]
fn a_scope_is_its_parent_and_one_link_on_every_target() {
    assert_eq!(size_of::<Link>(), 2 * size_of::<usize>());
    assert_eq!(size_of::<Scope<()>>(), size_of::<Link>());
    assert_eq!(
        size_of::<Scope<usize>>(),
        size_of::<Link>() + size_of::<usize>()
    );
    // No smaller than the two together, and no larger than rounding up to the alignment makes it.
    let (parent, link) = (size_of::<[u8; 9]>(), size_of::<Link>());
    let scope = size_of::<Scope<[u8; 9]>>();
    assert!(scope >= parent + link && scope < parent + link + align_of::<Link>());
}

/// A type named like `Scope` that is not one.
mod other {
    pub struct Scope<T>(#[allow(dead_code)] pub T);
}

#[test]
fn a_scope_is_told_by_its_type_name() {
    // What `Builder::attach` relies on to reject a mod of a scope. If a toolchain words type
    // names differently, this fails before a mod of a scope is silently accepted.
    assert!(is_scope_name(type_name::<Scope<()>>()));
    assert!(is_scope_name(type_name::<Scope<String>>()));
    assert!(is_scope_name(type_name::<Scope<Scope<Vec<u8>>>>()));
    assert!(is_scope_name(type_name::<Scope<other::Scope<u8>>>()));
    assert!(!is_scope_name(type_name::<String>()));
    assert!(!is_scope_name(type_name::<Option<Scope<u8>>>()));
    assert!(!is_scope_name(type_name::<Box<Scope<u8>>>()));
    assert!(!is_scope_name(type_name::<other::Scope<u8>>()));
    assert!(!is_scope_name(type_name::<(Scope<u8>, u8)>()));
}
