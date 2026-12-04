// The app groups registrations in a function of its own, and keeps the registry in a struct.
use core::{OpenWindow, Sink, Window};
use di::{Attach, Parent, Registry};
use mod_autosave::{AttachAutosave, Autosave};
use mod_backup::AttachBackup;
use mod_logger::Logger;
use mod_theme::DarkTheme;

// A group is a pair of registrations; its type has to be written out.
type Ui = (Attach<Window, DarkTheme>, Attach<Window, Logger>);
type Saving = ((Parent<Autosave>, Attach<Window, AttachAutosave>), Attach<Autosave, AttachBackup>);

fn ui(sink: &Sink) -> Ui {
    (mod_theme::register(), mod_logger::register(Some(sink.clone())))
}

fn saving(sink: &Sink) -> Saving {
    (mod_autosave::register(Some(sink.clone())), mod_backup::register(Some(sink.clone())))
}

fn main() {
    let sink = Sink::default();
    let registry = Registry::new().with(core::register()).with(ui(&sink)).with(saving(&sink));
    let mut window = core::open_window(&registry, "main");
    window.resize(1, 1);
    println!("{}", window.render());
    println!("registry: {}", std::any::type_name_of_val(&registry));
}
