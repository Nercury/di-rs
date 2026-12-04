//! App author: runs a registration twice, here of crates that only patch.

use di::Builder;
use editor_core::{WindowOps, open_window};
use mod_statusbar::StatusBar;

/// A mod crate's registration: a pure patch of `StatusBar`.
fn register_line_segment(builder: &mut Builder) {
    builder.attach(|_, bar: &mut StatusBar| bar.segments.push("ln".to_string()));
}

fn main() {
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    mod_theme::register(&mut builder);
    mod_statusbar::register(&mut builder, None);
    register_line_segment(&mut builder);
    register_line_segment(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();
    let window = open_window(cx, "main");
    println!("render: {} (wanted status[ln])", window.render(cx));
    println!("OUTCOME silent: every patch ran twice");
}
