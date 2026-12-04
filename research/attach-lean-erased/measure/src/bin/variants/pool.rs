//! A registry whose child nodes are recycled: when a scope dies, each node drops its child and
//! goes back to a free list that belongs to the mod that made it, and the next create of that mod
//! reuses it. After a warm-up, creating and dropping scopes allocates nothing for children.
//!
//! The price: free lists keep their high-water mark until the registry and the last node die, a
//! node is 16 bytes larger (its way back to the free list, and the `Option` around the child), and
//! every recycle goes through an `Rc` and a `RefCell`. With threads the free list would need a
//! lock, which is the work a general allocator already does.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::mem::{needs_drop, size_of};
use std::rc::Rc;

use crate::lab::{Identity, Lookup};

/// The children of one scope, newest first.
type Link = Option<Box<dyn Slot>>;

trait Slot {
    /// Drops the child, hands the emptied node back to its free list, and returns the next link.
    fn retire(self: Box<Self>) -> Link;
}

struct Node<C> {
    child: Option<C>,
    next: Link,
    home: Rc<FreeList<C>>,
}

type FreeList<C> = RefCell<Vec<Box<Node<C>>>>;

impl<C: 'static> Slot for Node<C> {
    fn retire(mut self: Box<Self>) -> Link {
        let next = self.next.take();
        // The child's own drop runs here, before the free list is borrowed.
        self.child = None;
        let home = self.home.clone();
        home.borrow_mut().push(self);
        next
    }
}

#[derive(Default)]
pub struct Children(Link);

impl Drop for Children {
    fn drop(&mut self) {
        let mut link = self.0.take();
        while let Some(node) = link {
            link = node.retire();
        }
    }
}

pub struct Scope<P> {
    #[allow(dead_code)] // held to be dropped, before the parent
    children: Children,
    pub parent: P,
}

#[derive(Default)]
pub struct Pooled {
    tables: Identity,
}

type Mod<P> = Box<dyn Fn(&Pooled, &mut P, &mut Children)>;

struct Mods<P>(Vec<Mod<P>>);

impl Pooled {
    pub fn attach<P: 'static, C: 'static>(&mut self, constructor: impl Fn(&Self, &mut P) -> C + 'static) {
        let free: Rc<FreeList<C>> = Rc::default();
        let erased: Mod<P> = Box::new(move |registry, parent, children| {
            let child = constructor(registry, parent);
            if size_of::<C>() == 0 && !needs_drop::<C>() {
                return;
            }
            let recycled = free.borrow_mut().pop();
            let mut node = recycled.unwrap_or_else(|| Box::new(Node { child: None, next: None, home: free.clone() }));
            node.child = Some(child);
            node.next = children.0.take();
            children.0 = Some(node);
        });
        let table = self.tables.table_mut(TypeId::of::<P>(), || Box::new(Mods::<P>(Vec::new())));
        table.downcast_mut::<Mods<P>>().expect("table of P").0.push(erased);
    }

    pub fn create<P: 'static>(&self, parent: P) -> Scope<P> {
        let mut scope = Scope { children: Children::default(), parent };
        let table: Option<&dyn Any> = self.tables.get(TypeId::of::<P>());
        if let Some(Mods(mods)) = table.and_then(|table| table.downcast_ref::<Mods<P>>()) {
            for run in mods {
                run(self, &mut scope.parent, &mut scope.children);
            }
        }
        scope
    }
}
