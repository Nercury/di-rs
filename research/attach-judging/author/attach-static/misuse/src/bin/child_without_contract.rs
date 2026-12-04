// Mistake: a mod of `Autosave` attaches a value that does not implement `AutosaveMod`.
use core::{OpenWindow, Sink};
use di::{Attach, Mod, Registry};
use mod_autosave::Autosave;

struct Stamp;
struct AttachStamp;
impl<C> Mod<Autosave, C> for AttachStamp {
    type Child = Stamp;
    fn attach(&self, _autosave: &mut Autosave, _cx: &C) -> Stamp {
        Stamp
    }
}
fn register() -> Attach<Autosave, AttachStamp> {
    di::attach(AttachStamp)
}

fn main() {
    let sink = Sink::default();
    let registry = Registry::new()
        .with(core::register())
        .with(mod_autosave::register(Some(sink.clone())))
        .with(register());
    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}
