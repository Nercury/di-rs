//! Tests of the child chain itself. They build chains directly, because through the public API a
//! scope has at most one child per registered mod.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use super::*;

fn push<C: 'static>(children: &mut Children, child: C) {
    children.push(Box::new(Node { older: None, child }));
}

#[test]
fn a_long_chain_drops_without_recursing() {
    // Drop glue, one stack frame per node, overflows a 1 MB stack at a few thousand nodes.
    let mut children = Children { newest: None };
    for index in 0..1_000_000u64 {
        push(&mut children, index);
    }
    drop(children);
}

#[test]
fn when_a_child_panics_in_its_drop_the_older_children_still_drop_in_order() {
    struct Noisy(&'static str, Rc<RefCell<Vec<&'static str>>>);
    impl Drop for Noisy {
        fn drop(&mut self) {
            self.1.borrow_mut().push(self.0);
        }
    }
    struct Bomb;
    impl Drop for Bomb {
        fn drop(&mut self) {
            panic!("a child panicked while it was dropped");
        }
    }

    let dropped = Rc::new(RefCell::new(Vec::new()));
    let mut children = Children { newest: None };
    push(&mut children, Noisy("first", dropped.clone()));
    push(&mut children, Noisy("second", dropped.clone()));
    push(&mut children, Bomb);
    push(&mut children, Noisy("fourth", dropped.clone()));
    assert!(catch_unwind(AssertUnwindSafe(|| drop(children))).is_err());
    assert_eq!(*dropped.borrow(), ["fourth", "second", "first"]);
}
