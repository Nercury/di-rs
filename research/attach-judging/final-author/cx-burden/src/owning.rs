//! An app type that owns the registry and its windows side by side. A scope holds no pointer to
//! the registry, so this is an ordinary struct: no lifetime, no `Rc`, nothing self-referential.
//! Its methods take the context from the registry they own, and its callers pass none.

use di::{Registry, Scope};
use editor_core::{Window, WindowOps, open_window};

pub struct App {
    registry: Registry,
    windows: Vec<Scope<Window>>,
}

impl App {
    pub fn new(registry: Registry) -> App {
        App { registry, windows: Vec::new() }
    }

    pub fn open(&mut self, title: &str) -> usize {
        self.windows.push(open_window(self.registry.cx(), title));
        self.windows.len() - 1
    }

    pub fn resize(&mut self, window: usize, width: u32, height: u32) {
        self.windows[window].resize(self.registry.cx(), width, height);
    }

    pub fn render(&self, window: usize) -> String {
        self.windows[window].render(self.registry.cx())
    }
}
