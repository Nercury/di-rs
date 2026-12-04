// Idea probe, on the unchanged embedded-slot `di`: keep the contract and the chain, but put the
// slot into a wrapper next to the parent instead of into the parent. The parent type then knows
// nothing of di, a hook gets the whole parent (no view struct, no `lend`), and a parent with its
// own `Drop` still dies after its mods.
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use di::{Host, Registry, Slot};

/// What di would provide: a parent of any type with the mods of contract `M` beside it.
pub struct Scoped<P, M: ?Sized + 'static = dyn Any> {
    mods: Slot<M>, // before `parent`: the mods die first, also when `P` has a `Drop` impl
    parent: P,
}

impl<P: 'static, M: ?Sized + 'static> Host for Scoped<P, M> {
    type Mod = M;
    fn slot(&mut self) -> &mut Slot<M> {
        &mut self.mods
    }
}

// ---- a core crate: a plain parent type with its own Drop, a contract, behaviour on the scope ----
type Log = Rc<RefCell<Vec<String>>>;

pub struct Pane {
    pub title: String,
    pub size: (u32, u32),
    log: Log,
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.log.borrow_mut().push("pane (its own Drop impl)".to_string());
    }
}

pub trait PaneMod: Any {
    /// The hook gets the whole parent.
    fn on_resize(&mut self, pane: &mut Pane) {
        let _ = pane;
    }
    /// Arguments may borrow: `out` is the caller's buffer.
    fn render(&self, pane: &Pane, out: &mut String) {
        let _ = (pane, out);
    }
}
di::contract!(PaneMod);

pub type OpenPane = Scoped<Pane, dyn PaneMod>;

pub fn open_pane(registry: &Registry, title: &str, log: &Log) -> OpenPane {
    registry.build(|mods| Scoped { mods, parent: Pane { title: title.to_string(), size: (800, 600), log: log.clone() } })
}

impl OpenPane {
    pub fn resize(&mut self, width: u32, height: u32) {
        let Scoped { mods, parent } = self;
        parent.size = (width, height);
        for m in mods.iter_mut() {
            m.on_resize(parent);
        }
    }

    pub fn render(&self, out: &mut String) {
        out.push_str(&format!("{} {}x{}", self.parent.title, self.parent.size.0, self.parent.size.1));
        for m in self.mods.iter() {
            m.render(&self.parent, out);
        }
    }
}

// ---- a mod crate: plain state, no Rc ----
struct Resizes {
    count: u32,
    log: Log,
}

impl PaneMod for Resizes {
    fn on_resize(&mut self, pane: &mut Pane) {
        self.count += 1;
        if pane.size.0 > 1000 {
            pane.size.0 = 1000; // the whole parent is reachable
        }
    }
    fn render(&self, _pane: &Pane, out: &mut String) {
        out.push_str(&format!(" resizes={}", self.count));
    }
}

impl Drop for Resizes {
    fn drop(&mut self) {
        self.log.borrow_mut().push(format!("mod: closed after {} resizes", self.count));
    }
}

fn main() {
    let log = Log::default();
    let mut registry = Registry::new();
    let sink = log.clone();
    registry.attach(move |_, pane: &mut OpenPane| {
        pane.parent.title.push('*'); // patch at creation
        Resizes { count: 0, log: sink.clone() }
    });

    let mut pane = open_pane(&registry, "main", &log);
    pane.resize(4000, 300);
    let mut out = String::new();
    pane.render(&mut out);
    println!("{out}");
    drop(pane);
    println!("{:?}", log.borrow());
}
