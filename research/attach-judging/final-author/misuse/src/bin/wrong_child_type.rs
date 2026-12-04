//! App author (or a mod author's accessor): asks for a child under a wrong type. A value created
//! through the registry rides as `Scope<T>`, a plain value as `T`; the mods of both are registered
//! for `T`.

use di::{Builder, Scope};
use editor_core::open_window;
use mod_autosave::Autosave;
use mod_backup::Backup;
use mod_clock::Clock;
use mod_logger::Logger;
use mod_statusbar::StatusBar;

fn main() {
    let mut builder = Builder::new();
    mod_logger::register(&mut builder, None);
    mod_statusbar::register(&mut builder, None);
    mod_clock::register(&mut builder, None);
    mod_autosave::register(&mut builder, None);
    mod_backup::register(&mut builder, None);
    let registry = builder.build();
    let mut window = open_window(registry.cx(), "main");

    println!("child::<Logger>:            {}", window.child::<Logger>().is_some());
    println!("child::<Scope<Logger>>:     {}", window.child::<Scope<Logger>>().is_some());
    println!("child::<Autosave>:          {}", window.child::<Autosave>().is_some());
    println!("child::<Scope<Autosave>>:   {}", window.child::<Scope<Autosave>>().is_some());
    println!("child::<StatusBar>:         {}", window.child::<StatusBar>().is_some());
    println!("child::<Scope<StatusBar>>:  {}", window.child::<Scope<StatusBar>>().is_some());
    println!("child::<Clock> (a grandchild): {}", window.child::<Clock>().is_some());
    println!("child::<Backup> (a grandchild): {}", window.child::<Backup>().is_some());
    println!("child_mut::<&'static str>:  {}", window.child_mut::<&'static str>().is_some());
    let backup = window.child::<Scope<Autosave>>().and_then(|autosave| autosave.child::<Backup>());
    println!("the backup, through the autosave's scope: {}", backup.is_some());
    println!("OUTCOME silent: a wrong type is `None`, like a mod that is not registered");
}
