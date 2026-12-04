//! Mod author: a mod whose value is itself a parent forgets to create the value through `cx`, so
//! the value's own mods never apply. Here a status bar mod written that way, with the clock.

use di::{Builder, Scope};
use editor_core::{Render, Window, WindowOps, open_window};
use mod_clock::Clock;
use mod_statusbar::StatusBar;

/// What `mod_statusbar::register` does, without `cx.create`.
fn register_statusbar(builder: &mut Builder) {
    builder.attach(|_, _: &mut Window| StatusBar::new(None)).on::<Render>(|_, _, bar, render| {
        render.out.push(' ');
        bar.render_into(render.out);
    });
}

fn main() {
    let mut builder = Builder::new();
    register_statusbar(&mut builder);
    mod_clock::register(&mut builder, None);
    let registry = builder.build();
    let cx = registry.cx();
    let window = open_window(cx, "main");
    println!("render: {} (wanted status[clock])", window.render(cx));
    println!(
        "child::<StatusBar>: {}, child::<Scope<StatusBar>>: {}, mod_statusbar::of: {}",
        window.child::<StatusBar>().is_some(),
        window.child::<Scope<StatusBar>>().is_some(),
        mod_statusbar::of(&window).is_some()
    );
    println!("a clock anywhere: {}", window.child::<Clock>().is_some());
    println!("OUTCOME silent: the status bar rides along, the clock mod never ran");
}
