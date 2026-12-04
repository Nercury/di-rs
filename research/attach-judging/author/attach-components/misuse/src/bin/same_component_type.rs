// Mistake (nobody's): two unrelated mods attach a component of the same type.
use di::Registry;
use editor_core::Window;

mod crate_a {
    pub fn register(registry: &mut di::Registry) {
        registry.attach(|_, _: &mut super::Window| String::from("a"));
    }
}
mod crate_b {
    pub fn register(registry: &mut di::Registry) {
        registry.attach(|_, _: &mut super::Window| String::from("b"));
    }
}

fn main() {
    let mut registry = Registry::new();
    crate_a::register(&mut registry);
    crate_b::register(&mut registry);
}
