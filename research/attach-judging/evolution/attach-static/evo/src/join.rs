//! A join of two INDEPENDENTLY owned parents on the unmodified static di: two mods (values with
//! `Rc` state) that share an index of live instances. This is the case the builder's sketch
//! leaves open; it needs run-time state, which lives in the mod values.
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use di::{Attach, Mod};

pub type Cell<C> = Rc<RefCell<Option<C>>>;

pub struct Side<L, C> {
    pub link: L,
    pub products: RefCell<Vec<Cell<C>>>,
}

pub struct Index<LA, LB, C> {
    a: RefCell<Vec<Weak<Side<LA, C>>>>,
    b: RefCell<Vec<Weak<Side<LB, C>>>>,
}

pub struct Membership<L, C>(pub Rc<Side<L, C>>);

impl<L, C> Membership<L, C> {
    pub fn live_products(&self) -> usize {
        self.0.products.borrow().iter().filter(|cell| cell.borrow().is_some()).count()
    }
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

/// The mod of the first parent type.
pub struct JoinA<LA, LB, C, FA, FP> {
    index: Rc<Index<LA, LB, C>>,
    link: FA,
    product: Rc<FP>,
}

/// The mod of the second parent type.
pub struct JoinB<LA, LB, C, FB, FP> {
    index: Rc<Index<LA, LB, C>>,
    link: FB,
    product: Rc<FP>,
}

impl<A, Cx, LA, LB, C, FA, FP> Mod<A, Cx> for JoinA<LA, LB, C, FA, FP>
where
    FA: Fn(&mut A) -> LA,
    FP: Fn(&LA, &LB) -> C,
{
    type Child = Membership<LA, C>;

    fn attach(&self, parent: &mut A, _cx: &Cx) -> Membership<LA, C> {
        let side = Rc::new(Side { link: (self.link)(parent), products: RefCell::default() });
        self.index.a.borrow_mut().push(Rc::downgrade(&side));
        let guard = Membership(side.clone());
        for partner in live(&self.index.b) {
            let cell = Rc::new(RefCell::new(Some((self.product)(&side.link, &partner.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        guard
    }
}

impl<B, Cx, LA, LB, C, FB, FP> Mod<B, Cx> for JoinB<LA, LB, C, FB, FP>
where
    FB: Fn(&mut B) -> LB,
    FP: Fn(&LA, &LB) -> C,
{
    type Child = Membership<LB, C>;

    fn attach(&self, parent: &mut B, _cx: &Cx) -> Membership<LB, C> {
        let side = Rc::new(Side { link: (self.link)(parent), products: RefCell::default() });
        self.index.b.borrow_mut().push(Rc::downgrade(&side));
        let guard = Membership(side.clone());
        for partner in live(&self.index.a) {
            let cell = Rc::new(RefCell::new(Some((self.product)(&partner.link, &side.link))));
            partner.products.borrow_mut().push(cell.clone());
            side.products.borrow_mut().push(cell);
        }
        guard
    }
}

/// The registration of a join: a pair of registrations, one mod per parent type. Its type
/// spells both mods, with the closure types as parameters.
pub type Join<A, B, LA, LB, C, FA, FB, FP> = (Attach<A, JoinA<LA, LB, C, FA, FP>>, Attach<B, JoinB<LA, LB, C, FB, FP>>);

pub fn join<A, B, LA, LB, C, FA, FB, FP>(link_a: FA, link_b: FB, product: FP) -> Join<A, B, LA, LB, C, FA, FB, FP>
where
    FA: Fn(&mut A) -> LA,
    FB: Fn(&mut B) -> LB,
    FP: Fn(&LA, &LB) -> C,
{
    let index = Rc::new(Index { a: RefCell::default(), b: RefCell::default() });
    let product = Rc::new(product);
    (
        di::attach(JoinA { index: index.clone(), link: link_a, product: product.clone() }),
        di::attach(JoinB { index, link: link_b, product }),
    )
}

#[allow(dead_code)]
struct Unused<T>(PhantomData<T>);

/// Only possible in a crate that owns `Membership` (this one) or `WindowMod` (core).
#[cfg(feature = "window-hook")]
impl<L, C> core::WindowMod for Membership<L, C> {}
