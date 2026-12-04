//! Route 1 for several parents, on the unchanged `di`: a join written as two ordinary mods.
//!
//! Each side attaches a [`Membership`] to its parent type. The two constructors share a weak
//! index of the live memberships of the other side. A product sits in a cell that both
//! memberships hold; whichever parent dies first empties it.
//!
//! What is new against the same helper on attach-lean-erased (../../evolution): the membership is
//! a child like any other, so the join registers hooks for events of both parents on it, and
//! those hooks reach the products through it. The product takes part in the behaviour of both
//! parents, but through a shared cell and a run-time borrow, not lent by one owner.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use di::{Attached, Builder, Cx};

/// A product in the cell both parents hold. Either parent empties it.
type Cell<C> = Rc<RefCell<Option<C>>>;

struct Side<L, C> {
    link: L,
    products: RefCell<Vec<Cell<C>>>,
}

struct Index<LA, LB, C> {
    a: RefCell<Vec<Weak<Side<LA, C>>>>,
    b: RefCell<Vec<Weak<Side<LB, C>>>>,
}

/// What rides in a joined parent's scope. Dropping it ends this parent's products.
pub struct Membership<L, C>(Rc<Side<L, C>>);

impl<L, C> Membership<L, C> {
    pub fn live_products(&self) -> usize {
        self.0.products.borrow().iter().filter(|cell| cell.borrow().is_some()).count()
    }

    /// Cells held, dead or alive (to show garbage).
    pub fn cells(&self) -> usize {
        self.0.products.borrow().len()
    }

    /// Lends every live product, oldest first.
    ///
    /// The list is read one entry at a time and not kept borrowed while `f` runs, so `f` may
    /// create a partner of this parent, which appends a product to the list.
    pub fn each(&self, mut f: impl FnMut(&C)) {
        let mut at = 0;
        loop {
            let Some(cell) = self.0.products.borrow().get(at).cloned() else { break };
            at += 1;
            if let Some(product) = &*cell.borrow() {
                f(product);
            }
        }
    }

    /// Lends every live product mutably, oldest first. See [`Membership::each`].
    pub fn each_mut(&self, mut f: impl FnMut(&mut C)) {
        let mut at = 0;
        loop {
            let Some(cell) = self.0.products.borrow().get(at).cloned() else { break };
            at += 1;
            if let Some(product) = &mut *cell.borrow_mut() {
                f(product);
            }
        }
    }

    /// The obvious way to write [`Membership::each`]: the list stays borrowed while `f` runs.
    /// Kept to show the trap: an `f` that creates a partner panics with `BorrowMutError`.
    pub fn each_keeping_the_list_borrowed(&self, mut f: impl FnMut(&C)) {
        for cell in self.0.products.borrow().iter() {
            if let Some(product) = &*cell.borrow() {
                f(product);
            }
        }
    }
}

impl<L, C> Drop for Membership<L, C> {
    fn drop(&mut self) {
        let cells = std::mem::take(&mut *self.0.products.borrow_mut());
        for cell in cells.into_iter().rev() {
            let product = cell.borrow_mut().take();
            drop(product);
        }
    }
}

fn live<L, C>(sides: &RefCell<Vec<Weak<Side<L, C>>>>) -> Vec<Rc<Side<L, C>>> {
    let mut sides = sides.borrow_mut();
    sides.retain(|side| side.strong_count() > 0);
    sides.iter().filter_map(Weak::upgrade).collect()
}

/// Registers a join of `A` and `B`: for every pair of a live `A` and a live `B`, `product` runs
/// once with the links the two parents handed out, and its result lives until either dies.
///
/// `hooks_a` and `hooks_b` get the handle of each side's membership to register hooks on. They
/// are closures and not a returned value because an [`Attached`] borrows the builder: the first
/// side's handle has to be given up before the second side can be attached.
///
/// A membership is installed in the index before its products are made, so a product constructor
/// that panics leaves no product behind, and one that creates a partner pairs with it.
#[track_caller]
pub fn join<A, B, LA, LB, C>(
    builder: &mut Builder,
    link_a: impl Fn(&mut A) -> LA + 'static,
    link_b: impl Fn(&mut B) -> LB + 'static,
    product: impl Fn(Cx<'_>, &LA, &LB) -> C + 'static,
    hooks_a: impl FnOnce(Attached<'_, A, Membership<LA, C>>),
    hooks_b: impl FnOnce(Attached<'_, B, Membership<LB, C>>),
) where
    A: 'static,
    B: 'static,
    LA: 'static,
    LB: 'static,
    C: 'static,
{
    let index = Rc::new(Index { a: RefCell::default(), b: RefCell::default() });
    let product = Rc::new(product);

    let (for_a, make) = (index.clone(), product.clone());
    hooks_a(builder.attach(move |cx, parent: &mut A| {
        let side = Rc::new(Side { link: link_a(parent), products: RefCell::default() });
        for_a.a.borrow_mut().push(Rc::downgrade(&side));
        let membership = Membership(side.clone());
        for partner in live(&for_a.b) {
            let cell = Rc::new(RefCell::new(Some(make(cx, &side.link, &partner.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        membership
    }));
    hooks_b(builder.attach(move |cx, parent: &mut B| {
        let side = Rc::new(Side { link: link_b(parent), products: RefCell::default() });
        index.b.borrow_mut().push(Rc::downgrade(&side));
        let membership = Membership(side.clone());
        for partner in live(&index.a) {
            let cell = Rc::new(RefCell::new(Some(product(cx, &partner.link, &side.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        membership
    }));
}
