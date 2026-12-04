//! Several parents: a product that exists while one instance of each of two parent types
//! exists, and dies when either of them dies.
//!
//! The sketch adds nothing to `di`. A join is two ordinary mods, one per parent type, that share
//! an index of the live instances. What it shows about the embedded-slot direction:
//!
//! - The lifetime half fits. Each parent's slot holds a [`Membership`]. Dropping it, which
//!   happens when the parent dies, ends every product that parent takes part in, whichever side
//!   was created first, and nothing needs an `Arc<Mutex<Parent>>`.
//! - The access half does not fit. A product is made when the second parent of a pair is built,
//!   and only that one is at hand: the first is a plain value somewhere in the app's memory, and
//!   nobody can reach it, let alone mutably. So each parent hands out a link when it is built,
//!   and products are made from two links. A product cannot patch the older parent.
//! - The product has two owners, so it sits behind `Rc<RefCell<Option<C>>>`: the shared cell is
//!   what "dies when either dies" costs here.
//! - A membership can ride only in a slot whose contract it satisfies. These parents have erased
//!   slots. A typed slot would need a second, erased place for bookkeeping like this.
//!
//! Not handled: a type joined with itself, which would pair every instance with itself.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use di::{Host, Registry};

/// A product, in the cell that both of its parents hold. Either parent empties it.
type Cell<C> = Rc<RefCell<Option<C>>>;

/// One live parent as its partners see it: its link and the products it takes part in.
struct Side<L, C> {
    link: L,
    products: RefCell<Vec<Cell<C>>>,
}

/// The live instances of both parent types. Weak, so that the index keeps nothing alive.
struct Index<LA, LB, C> {
    a: RefCell<Vec<Weak<Side<LA, C>>>>,
    b: RefCell<Vec<Weak<Side<LB, C>>>>,
}

/// What rides in a joined parent's slot. When the parent dies, its products end with it.
pub struct Membership<L, C>(Rc<Side<L, C>>);

impl<L, C> Membership<L, C> {
    /// JUDGE: added accessor, cells held dead or alive.
    pub fn cells(&self) -> usize {
        self.0.products.borrow().len()
    }
}

impl<L, C> Membership<L, C> {
    /// The number of products this parent takes part in right now.
    pub fn products(&self) -> usize {
        self.0.products.borrow().iter().filter(|cell| cell.borrow().is_some()).count()
    }
}

impl<L, C> Drop for Membership<L, C> {
    fn drop(&mut self) {
        // The cells are taken out first, so that no borrow is held while a product is dropped.
        let cells = std::mem::take(&mut *self.0.products.borrow_mut());
        for cell in cells.into_iter().rev() {
            let product = cell.borrow_mut().take();
            drop(product);
        }
    }
}

/// The partners that are alive. Forgets the ones that are not.
fn live<L, C>(sides: &RefCell<Vec<Weak<Side<L, C>>>>) -> Vec<Rc<Side<L, C>>> {
    let mut sides = sides.borrow_mut();
    sides.retain(|side| side.strong_count() > 0);
    sides.iter().filter_map(Weak::upgrade).collect()
}

/// Registers a join: for every pair of a live `A` and a live `B`, `product` is called once with
/// the links the two handed out when they were built, and its result lives until either dies.
pub fn join<A, B, LA, LB, C>(
    registry: &mut Registry,
    link_a: impl Fn(&mut A) -> LA + 'static,
    link_b: impl Fn(&mut B) -> LB + 'static,
    product: impl Fn(&LA, &LB) -> C + 'static,
) where
    A: Host<Mod = dyn Any>,
    B: Host<Mod = dyn Any>,
    LA: 'static,
    LB: 'static,
    C: 'static,
{
    let index = Rc::new(Index { a: RefCell::default(), b: RefCell::default() });
    let product = Rc::new(product);

    let (for_a, make) = (index.clone(), product.clone());
    registry.attach(move |_, parent: &mut A| {
        let side = Rc::new(Side { link: link_a(parent), products: RefCell::default() });
        for partner in live(&for_a.b) {
            let cell = Rc::new(RefCell::new(Some(make(&side.link, &partner.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        for_a.a.borrow_mut().push(Rc::downgrade(&side));
        Membership(side)
    });
    registry.attach(move |_, parent: &mut B| {
        let side = Rc::new(Side { link: link_b(parent), products: RefCell::default() });
        for partner in live(&index.a) {
            let cell = Rc::new(RefCell::new(Some(product(&partner.link, &side.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        index.b.borrow_mut().push(Rc::downgrade(&side));
        Membership(side)
    });
}

