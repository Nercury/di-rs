// What core has to write in the lean-erased direction so that a resize hook can change the
// window: hooks live inside the window, so they are moved out for the call and put back.
use std::cell::Cell;
use std::rc::Rc;

type ResizeHook = Box<dyn FnMut(&mut Panel, u32, u32)>;

pub struct Panel {
    pub title: String,
    pub size: (u32, u32),
    resize_hooks: Vec<ResizeHook>,
}

impl Panel {
    pub fn on_resize(&mut self, hook: impl FnMut(&mut Panel, u32, u32) + 'static) {
        self.resize_hooks.push(Box::new(hook));
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        let mut hooks = std::mem::take(&mut self.resize_hooks);
        for hook in &mut hooks {
            hook(self, width, height); // a hook that calls self.resize() here reaches no hooks
        }
        // hooks added during the calls sit in self.resize_hooks now; keep both, old ones first
        hooks.append(&mut self.resize_hooks);
        self.resize_hooks = hooks;
        // if a hook panicked, every hook is lost: the Vec was moved out (needs a drop guard)
    }
}

struct Guard {
    capped: Rc<Cell<u32>>,
}

fn main() {
    let mut builder = di::Builder::new();
    builder.attach(|_, panel: &mut Panel| {
        let capped = Rc::new(Cell::new(0));
        let counted = capped.clone();
        panel.on_resize(move |panel, width, _| {
            if width > 1000 {
                panel.size.0 = 1000;
                counted.set(counted.get() + 1);
            }
            if !panel.title.ends_with('*') {
                panel.title.push('*');
            }
        });
        Guard { capped }
    });
    let registry = builder.build();
    let mut panel = registry.create(Panel { title: "main".to_string(), size: (800, 600), resize_hooks: Vec::new() });
    panel.resize(4000, 600);
    println!(
        "after resize: title={:?} size={:?} capped={:?}",
        panel.title,
        panel.size,
        panel.child::<Guard>().map(|guard| guard.capped.get())
    );
}
