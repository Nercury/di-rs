// Mistake: registering after the registry was built.
use core::Log;
use di::Builder;

fn main() {
    let log = Log::new();
    let builder = Builder::new();
    let mut registry = builder.build();
    mod_autosave::register(&mut registry, Some(log.clone()));
}
