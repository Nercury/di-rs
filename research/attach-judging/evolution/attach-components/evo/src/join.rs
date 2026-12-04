//! A join of two parent types written as two ordinary component mods on the UNMODIFIED di API.
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use di::Registry;

pub type Cell<C> = Rc<RefCell<Option<C>>>;

pub struct Side<L, C> {
    pub link: L,
    pub products: RefCell<Vec<Cell<C>>>,
}

struct Index<LA, LB, C> {
    a: RefCell<Vec<Weak<Side<LA, C>>>>,
    b: RefCell<Vec<Weak<Side<LB, C>>>>,
}

/// The two sides need different component types: a scope holds one component per type, so a
/// self-join (A == B) would otherwise be rejected as a duplicate component.
pub struct SideA;
pub struct SideB;

/// `K` is a key type naming the join, `S` the side.
pub struct Membership<L, C, K, S>(pub Rc<Side<L, C>>, PhantomData<fn() -> (K, S)>);

impl<L, C, K, S> Membership<L, C, K, S> {
    pub fn live_products(&self) -> usize {
        self.0.products.borrow().iter().filter(|cell| cell.borrow().is_some()).count()
    }
    pub fn cells(&self) -> usize {
        self.0.products.borrow().len()
    }
    /// Lets a hook of this parent visit each live product.
    pub fn each(&self, mut visit: impl FnMut(&mut C)) {
        let cells: Vec<Cell<C>> = self.0.products.borrow().clone();
        for cell in cells {
            if let Some(product) = cell.borrow_mut().as_mut() {
                visit(product);
            }
        }
    }
}

impl<L, C, K, S> Drop for Membership<L, C, K, S> {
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

/// Returns nothing: the `Attached` handles borrow the registry one at a time, so hooks for the
/// two memberships are registered through the two closures `hooks_a` / `hooks_b`.
pub fn join<K, A, B, LA, LB, C>(
    registry: &mut Registry,
    link_a: impl Fn(&mut A) -> LA + 'static,
    link_b: impl Fn(&mut B) -> LB + 'static,
    product: impl Fn(&Registry, &LA, &LB) -> C + 'static,
    hooks_a: impl FnOnce(di::Attached<'_, A, Membership<LA, C, K, SideA>>),
    hooks_b: impl FnOnce(di::Attached<'_, B, Membership<LB, C, K, SideB>>),
) where
    K: 'static,
    A: 'static,
    B: 'static,
    LA: 'static,
    LB: 'static,
    C: 'static,
{
    let index = Rc::new(Index { a: RefCell::default(), b: RefCell::default() });
    let product = Rc::new(product);

    let (for_a, make) = (index.clone(), product.clone());
    let attached = registry.attach(move |registry, parent: &mut A| {
        let side = Rc::new(Side { link: link_a(parent), products: RefCell::default() });
        for_a.a.borrow_mut().push(Rc::downgrade(&side));
        let guard = Membership(side.clone(), PhantomData);
        for partner in live(&for_a.b) {
            let cell = Rc::new(RefCell::new(Some(make(registry, &side.link, &partner.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        guard
    });
    hooks_a(attached);
    let attached = registry.attach(move |registry, parent: &mut B| {
        let side = Rc::new(Side { link: link_b(parent), products: RefCell::default() });
        index.b.borrow_mut().push(Rc::downgrade(&side));
        let guard = Membership(side.clone(), PhantomData);
        for partner in live(&index.a) {
            let cell = Rc::new(RefCell::new(Some(product(registry, &partner.link, &side.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        guard
    });
    hooks_b(attached);
}
