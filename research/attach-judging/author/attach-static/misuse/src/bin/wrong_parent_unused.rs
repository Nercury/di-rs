// The same mistake as wrong_parent, in an app that never creates the parent: nothing is reported.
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

fn register() -> Attach<Autosave, Tagger> {
    di::attach(Tagger)
}

fn main() {
    let registry = Registry::new().with(di::parent::<Autosave>()).with(register());
    let _ = registry;
    println!("compiled: the wrong registration is not reported until an Autosave is created");
}
