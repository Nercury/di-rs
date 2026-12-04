//! Can a bookkeeping value (a join's membership) ride in a TYPED slot without changing the
//! parent's layout? Uses di-rider: di plus `Rider<T>` and one extra impl in `contract!` (22 lines).
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use di_rider::{Host, Registry, Slot};

pub trait PanelMod: Any {
    fn on_resize(&mut self, _width: &mut u32) {}
}
di_rider::contract!(PanelMod);

pub struct Panel {
    mods: Slot<dyn PanelMod>,
    pub width: u32,
}

impl Host for Panel {
    type Mod = dyn PanelMod;
    fn slot(&mut self) -> &mut Slot<dyn PanelMod> {
        &mut self.mods
    }
}

impl Panel {
    fn resize(&mut self, width: u32) {
        self.width = width;
        for m in self.mods.iter_mut() {
            m.on_resize(&mut self.width);
        }
    }
}

/// A value of some third crate: it implements no contract.
struct Membership(Rc<Cell<u32>>);
impl Drop for Membership {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 100);
    }
}

struct Doubler;
impl PanelMod for Doubler {
    fn on_resize(&mut self, width: &mut u32) {
        *width *= 2;
    }
}

#[test]
fn a_foreign_value_rides_in_a_typed_slot() {
    let seen = Rc::new(Cell::new(0));
    let mut registry = Registry::new();
    let s = seen.clone();
    registry.attach_rider(move |_, _: &mut Panel| Membership(s.clone()));
    registry.attach(|_, _: &mut Panel| Doubler);
    let mut panel = registry.build(|mods| Panel { mods, width: 1 });
    panel.resize(10);
    assert_eq!(panel.width, 20);
    assert_eq!(panel.mods.len(), 2);
    assert!(panel.mods.rider::<Membership>().is_some());
    drop(panel);
    assert_eq!(seen.get(), 100);
    println!("RIDER embedded-slot: a non-contract value rides in Slot<dyn PanelMod>; size_of Slot = {}", size_of::<Slot<dyn PanelMod>>());
}
