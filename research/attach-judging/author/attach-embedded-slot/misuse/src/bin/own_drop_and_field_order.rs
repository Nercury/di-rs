// Mistakes of a parent's author: (a) a `Drop` impl that does not clear the slot first,
// (b) the slot is not the first field.
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use di::{Host, Registry, Slot};

type Log = Rc<RefCell<Vec<String>>>;

struct Note(&'static str, Log);
impl Drop for Note {
    fn drop(&mut self) {
        self.1.borrow_mut().push(self.0.to_string());
    }
}

struct WithDrop {
    mods: Slot,
    log: Log,
}
impl Host for WithDrop {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}
impl Drop for WithDrop {
    fn drop(&mut self) {
        self.log.borrow_mut().push("parent (its Drop impl)".to_string());
    }
}

struct SlotLast {
    #[allow(dead_code)]
    data: Note,
    mods: Slot,
}
impl Host for SlotLast {
    type Mod = dyn Any;
    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}

fn main() {
    let log = Log::default();
    let mut registry = Registry::new();
    let l = log.clone();
    registry.attach(move |_, _: &mut WithDrop| Note("child", l.clone()));
    let l = log.clone();
    registry.attach(move |_, _: &mut SlotLast| Note("child", l.clone()));

    drop(registry.build(|mods| WithDrop { mods, log: log.clone() }));
    println!("(a) own Drop, no clear: {:?}", std::mem::take(&mut *log.borrow_mut()));
    drop(registry.build(|mods| SlotLast { data: Note("parent's data", log.clone()), mods }));
    println!("(b) slot declared last:  {:?}", std::mem::take(&mut *log.borrow_mut()));
}
