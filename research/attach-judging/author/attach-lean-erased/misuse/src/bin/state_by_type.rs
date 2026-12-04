// Idea probe, on the unchanged lean-erased `di`: is the Rc really forced? Here the parent keeps
// plain `fn` hooks that take the scope, behaviour is invoked on the scope, and a hook finds its
// mod's state among the scope's children by type. No Rc, no Weak, no boxed closure.
use std::cell::RefCell;
use std::rc::Rc;

use di::{Builder, Cx, Scope};

type Log = Rc<RefCell<Vec<String>>>; // test scaffolding only

pub struct Panel {
    pub title: String,
    pub size: (u32, u32),
    resize_hooks: Vec<fn(&mut Scope<Panel>)>,
    render_hooks: Vec<fn(&Scope<Panel>, &mut String)>,
}

impl Panel {
    pub fn on_resize(&mut self, hook: fn(&mut Scope<Panel>)) {
        self.resize_hooks.push(hook);
    }
    pub fn on_render(&mut self, hook: fn(&Scope<Panel>, &mut String)) {
        self.render_hooks.push(hook);
    }
}

pub trait PanelOps {
    fn resize(&mut self, width: u32, height: u32);
    fn render(&self) -> String;
}

impl PanelOps for Scope<Panel> {
    fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        for index in 0..self.resize_hooks.len() {
            let hook = self.resize_hooks[index]; // a fn pointer is Copy: no borrow is held
            hook(self);
        }
    }
    fn render(&self) -> String {
        let mut out = format!("{} {}x{}", self.title, self.size.0, self.size.1);
        for hook in &self.render_hooks {
            hook(self, &mut out);
        }
        out
    }
}

pub fn open_panel(cx: Cx<'_>, title: &str) -> Scope<Panel> {
    cx.create(Panel { title: title.to_string(), size: (800, 600), resize_hooks: Vec::new(), render_hooks: Vec::new() })
}

// ---- a stateful mod: a plain struct ----
struct Counter {
    resizes: u32,
    log: Log,
}

impl Drop for Counter {
    fn drop(&mut self) {
        self.log.borrow_mut().push(format!("counter: closed after {} resizes", self.resizes));
    }
}

fn register(builder: &mut Builder, log: Log) {
    builder.attach(move |_, panel: &mut Panel| {
        panel.on_resize(|scope| {
            if scope.size.0 > 1000 {
                scope.size.0 = 1000; // the hook reaches the whole parent
            }
            if let Some(counter) = scope.child_mut::<Counter>() {
                counter.resizes += 1;
            }
        });
        panel.on_render(|scope, out| {
            if let Some(counter) = scope.child::<Counter>() {
                out.push_str(&format!(" resizes={}", counter.resizes));
            }
        });
        Counter { resizes: 0, log: log.clone() }
    });
}

fn main() {
    let log = Log::default();
    let mut builder = Builder::new();
    register(&mut builder, log.clone());
    let registry = builder.build();
    let mut panel = open_panel(registry.cx(), "main");
    panel.resize(4000, 300);
    panel.resize(640, 480);
    println!("{}", panel.render());
    let bare: Panel = panel.into_parent();
    println!("{:?}", log.borrow());
    // The hooks stay in the bare panel, but they are inert: behaviour is only on the scope.
    println!("hooks left in the bare panel: {}", bare.resize_hooks.len() + bare.render_hooks.len());
}
