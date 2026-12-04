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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use di::{Hosted, Registry};

    use super::{Membership, join};

    struct Room(&'static str);
    struct Guest(&'static str);

    type Log = Rc<RefCell<Vec<String>>>;

    /// A guest in a room. Says so when it begins and when it ends.
    struct Visit {
        label: String,
        log: Log,
    }

    impl Drop for Visit {
        fn drop(&mut self) {
            self.log.borrow_mut().push(format!("end {}", self.label));
        }
    }

    #[test]
    fn a_product_lives_while_both_parents_live() {
        let log = Log::default();
        let mut registry = Registry::new();
        let visits = log.clone();
        join(
            &mut registry,
            |room: &mut Hosted<Room>| room.0,
            |guest: &mut Hosted<Guest>| guest.0,
            move |room, guest| {
                let label = format!("{room}/{guest}");
                visits.borrow_mut().push(format!("begin {label}"));
                Visit { label, log: visits.clone() }
            },
        );
        let take = |log: &Log| std::mem::take(&mut *log.borrow_mut());
        let products = |room: &Hosted<Room>| room.mods().get::<Membership<&str, Visit>>().map(Membership::products);

        let hall = registry.host(Room("hall"));
        assert!(take(&log).is_empty(), "one parent alone makes no product");
        let ann = registry.host(Guest("ann"));
        let bob = registry.host(Guest("bob"));
        assert_eq!(take(&log), ["begin hall/ann", "begin hall/bob"]);
        assert_eq!(products(&hall), Some(2));

        drop(ann);
        assert_eq!(take(&log), ["end hall/ann"], "the product ends with the parent built second");
        assert_eq!(products(&hall), Some(1));

        let den = registry.host(Room("den"));
        assert_eq!(take(&log), ["begin den/bob"], "a dead parent is not paired again");

        drop(hall);
        assert_eq!(take(&log), ["end hall/bob"], "the product ends with the parent built first");
        drop(bob);
        assert_eq!(take(&log), ["end den/bob"]);
        drop(den);
        assert!(take(&log).is_empty());
    }
}
