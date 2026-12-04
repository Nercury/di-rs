// Mistake: the holder asks for the child by the type the mod crate documents (`Autosave`)
// instead of the type that is really stored (`Rc<Scope<Autosave>>`).
use core::Log;
use di::Builder;
use mod_autosave::Autosave;

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_autosave::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let window = core::open_window(registry.cx(), "main");
    println!("child::<Autosave>(): {}", window.child::<Autosave>().is_some());
    println!("child::<di::Scope<Autosave>>(): {}", window.child::<di::Scope<Autosave>>().is_some());
    println!("mod_autosave::of(): {}", mod_autosave::of(&window).is_some());
}
