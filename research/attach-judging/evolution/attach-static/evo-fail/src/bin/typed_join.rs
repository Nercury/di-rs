//! Must not compile without the `control` feature: a join whose first parent is the scenario's
//! Window. Every child of a Window has to implement core::WindowMod, and the join's Membership
//! is a type of another crate. With `control`, evo implements the hook trait for its Membership.
use core::{OpenWindow, Window};
use di::{Create, Registry};
use evo::join::join;

struct Tab(&'static str);

fn main() {
    let registry = Registry::new()
        .with(core::register())
        .with(di::parent::<Tab>())
        .with(mod_theme::register())
        .with(join(|window: &mut Window| window.title.clone(), |tab: &mut Tab| tab.0, |window: &String, tab: &&str| format!("{window}/{tab}")));

    let window = core::open_window(&registry, "main");
    let _tab = registry.create(Tab("t"));
    println!("{}", window.render());
}
