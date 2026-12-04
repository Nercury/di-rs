// A core author wants an event that lends a buffer instead of owning one.
use di::{Registry, Scope};

pub struct Panel;

pub struct Paint<'a> {
    pub out: &'a mut String,
}

pub fn paint(panel: &mut Scope<Panel>, out: &mut String) {
    panel.emit(&mut Paint { out });
}

fn main() {
    let registry = Registry::new();
    let mut panel = registry.create(Panel);
    let mut out = String::new();
    paint(&mut panel, &mut out);
}
