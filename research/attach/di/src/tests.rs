//! Tests of the parts no public call reaches directly: the chain of children on its own, at a
//! length no registry would give it, and what the identity hasher assumes about `TypeId`.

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
    thread.expect("the thread starts").join().expect("the chain drops");
}

#[test]
fn a_chain_keeps_its_children_oldest_first_and_drops_them_newest_first() {
    let dropped = Rc::new(RefCell::new(Vec::new()));
    let chain = chain_of(["first", "second", "third"].map(|name| Noisy(name, dropped.clone())));
    let oldest = chain.oldest.as_ref().and_then(|node| node.value.downcast_ref::<Noisy>());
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
    tail = &mut tail.insert(Box::new(Node { next: None, value: noisy("first") })).next;
    tail = &mut tail.insert(Box::new(Node { next: None, value: noisy("second") })).next;
    tail = &mut tail.insert(Box::new(Node { next: None, value: Bomb(noisy("third")) })).next;
    *tail = Some(Box::new(Node { next: None, value: noisy("fourth") }));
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
    assert_eq!((calls.words, calls.others), (1, 0), "IdHasher keeps one u64 and expects to get exactly one");
}

#[test]
fn the_sizes_the_docs_state() {
    assert_eq!(size_of::<Link>(), 16);
    assert_eq!(size_of::<Scope<()>>(), 16);
    assert_eq!(size_of::<Scope<u64>>(), 24);
    assert_eq!(size_of::<Node<u64>>(), 24);
    assert_eq!(size_of::<Node<()>>(), 16);
    assert_eq!(size_of::<Cx<'_>>(), 16);
}
