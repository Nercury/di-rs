// Mistake: the app forgets to import the trait that carries the behaviour.
use di::Registry;

fn main() {
    let registry = Registry::new().with(core::register());
    let mut window = core::open_window(&registry, "main");
    window.resize(1, 1);
    println!("{}", window.render());
}
