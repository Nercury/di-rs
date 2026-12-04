// Mistake: the mod is implemented for one parent type and registered for another.
use core::{OpenWindow, Sink};
use di::{Attach, Mod, Registry};
use mod_autosave::Autosave;
use mod_statusbar::StatusBar;

struct Tagger;
impl<C> Mod<StatusBar, C> for Tagger {
    type Child = ();
    fn attach(&self, bar: &mut StatusBar, _cx: &C) {
        bar.segments.push("tag".to_string());
    }
}

// The registration function names the wrong parent.
fn register() -> Attach<Autosave, Tagger> {
    di::attach(Tagger)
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
