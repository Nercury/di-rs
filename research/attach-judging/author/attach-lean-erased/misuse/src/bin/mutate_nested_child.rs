// The holder of a window wants to change the status bar (add a segment) and the clock (tick).
// The status bar is stored as `Rc<Scope<StatusBar>>` because the window's render hook needs it.
use std::rc::Rc;

use core::Log;
use di::{Builder, Scope};
use mod_clock::Clock;
use mod_statusbar::{Attached, StatusBar};

fn main() {
    let log = Log::new();
    let mut builder = Builder::new();
    mod_statusbar::register(&mut builder, Some(log.clone()));
    mod_clock::register(&mut builder, Some(log.clone()));
    let registry = builder.build();
    let mut window = core::open_window(registry.cx(), "main");

    let attached: &mut Attached = window.child_mut::<Attached>().expect("status bar attached");
    println!("strong={} weak={}", Rc::strong_count(attached), Rc::weak_count(attached));
    let bar: Option<&mut Scope<StatusBar>> = Rc::get_mut(attached);
    match bar {
        Some(bar) => {
            bar.segments.push("ln 1".to_string());
            bar.child_mut::<Clock>().unwrap().ticks += 1;
            println!("mutated the status bar");
        }
        None => println!("Rc::get_mut is None: the status bar and its clock cannot be mutated by the holder"),
    }
    println!("render: {}", window.render());
}
