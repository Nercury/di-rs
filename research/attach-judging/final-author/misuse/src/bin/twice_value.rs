//! App author: runs the registration of a crate that attaches a value twice.
//!
//! `twice_value`          the mod crate's `register` as the scenario's mods write it
//! `twice_value tracked`  the same registration written with `#[track_caller]`

use di::Builder;
use editor_core::{Log, Window};

struct Session;

/// A mod crate's registration that passes its caller on to `attach`.
#[track_caller]
fn register_tracked(builder: &mut Builder) {
    builder.attach(|_, _: &mut Window| Session);
}

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    if std::env::args().nth(1).is_some_and(|arg| arg == "tracked") {
        register_tracked(&mut builder);
        println!("first registration done; the second follows on line {}", line!() + 1);
        register_tracked(&mut builder);
    } else {
        mod_autosave::register(&mut builder, Some(log.clone()));
        println!("first registration done; the second follows on line {}", line!() + 1);
        mod_autosave::register(&mut builder, Some(log.clone()));
    }
    println!("OUTCOME silent: not reached if the second registration is rejected");
}
