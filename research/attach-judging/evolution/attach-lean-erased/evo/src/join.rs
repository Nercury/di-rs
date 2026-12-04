//! A join of two parent types written as two ordinary mods on the UNMODIFIED di public API.
//! Product = Fn(Cx, &LA, &LB) -> C, where LA/LB are "links" each parent hands out when built.
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use di::{Builder, Cx};

/// A product in the cell both parents hold. Either parent empties it.
pub type Cell<C> = Rc<RefCell<Option<C>>>;

pub struct Side<L, C> {
    pub link: L,
    pub products: RefCell<Vec<Cell<C>>>,
}

struct Index<LA, LB, C> {
    a: RefCell<Vec<Weak<Side<LA, C>>>>,
    b: RefCell<Vec<Weak<Side<LB, C>>>>,
}

/// What rides in a joined parent's scope. Dropping it ends this parent's products.
pub struct Membership<L, C>(pub Rc<Side<L, C>>);

impl<L, C> Membership<L, C> {
    pub fn live_products(&self) -> usize {
        self.0.products.borrow().iter().filter(|cell| cell.borrow().is_some()).count()
    }
    /// Cells held, dead or alive (to show garbage).
    pub fn cells(&self) -> usize {
        self.0.products.borrow().len()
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

/// `guard_first`: install the Membership (the Drop guard) and the index entry BEFORE products
/// are made (my fix); false reproduces the order of the embedded-slot builder's sketch.
pub fn join<A, B, LA, LB, C>(
    builder: &mut Builder,
    guard_first: bool,
    link_a: impl Fn(&mut A) -> LA + 'static,
    link_b: impl Fn(&mut B) -> LB + 'static,
    product: impl Fn(Cx<'_>, &LA, &LB) -> C + 'static,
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
    builder.attach(move |cx, parent: &mut A| {
        let side = Rc::new(Side { link: link_a(parent), products: RefCell::default() });
        let guard = if guard_first {
            for_a.a.borrow_mut().push(Rc::downgrade(&side));
            Some(Membership(side.clone()))
        } else {
            None
        };
        for partner in live(&for_a.b) {
            let cell = Rc::new(RefCell::new(Some(make(cx, &side.link, &partner.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        match guard {
            Some(guard) => guard,
            None => {
                for_a.a.borrow_mut().push(Rc::downgrade(&side));
                Membership(side)
            }
        }
    });
    builder.attach(move |cx, parent: &mut B| {
        let side = Rc::new(Side { link: link_b(parent), products: RefCell::default() });
        let guard = if guard_first {
            index.b.borrow_mut().push(Rc::downgrade(&side));
            Some(Membership(side.clone()))
        } else {
            None
        };
        for partner in live(&index.a) {
            let cell = Rc::new(RefCell::new(Some(product(cx, &partner.link, &side.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        match guard {
            Some(guard) => guard,
            None => {
                index.b.borrow_mut().push(Rc::downgrade(&side));
                Membership(side)
            }
        }
    });
}
