// Mistake: the app forgets core's own registration (the declaration of `Window`).
use core::OpenWindow;
use di::Registry;

fn main() {
    let registry = Registry::new().with(mod_theme::register());
    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}
