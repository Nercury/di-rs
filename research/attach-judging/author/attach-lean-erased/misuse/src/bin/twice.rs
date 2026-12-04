// Mistake: the app runs one crate's registration twice.
use core::Log;
use di::Builder;

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_autosave::register(&mut builder, Some(log.clone()));
    mod_autosave::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let window = core::open_window(registry.cx(), "main");
    println!("render: {}", window.render());
}
