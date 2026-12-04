//! App author: holds two registries (say the full one and a slim one for previews) and passes
//! the context of the wrong one to a behaviour call. The scope does not know its registry; the
//! context decides which hooks run.
//!
//! `wrong_cx`          the slim registry attaches a prefix of the full one's values: silent
//! `wrong_cx reorder`  the slim registry attaches other values: a panic that names the cause

use di::Builder;
use editor_core::{WindowOps, open_window};

fn main() {
    let reorder = std::env::args().nth(1).is_some_and(|arg| arg == "reorder");
    let mut full = Builder::new();
    mod_theme::register(&mut full);
    mod_logger::register(&mut full, None);
    mod_statusbar::register(&mut full, None);
    mod_clock::register(&mut full, None);
    mod_autosave::register(&mut full, None);
    let full = full.build();

    let mut slim = Builder::new();
    if reorder {
        mod_statusbar::register(&mut slim, None);
    }
    mod_logger::register(&mut slim, None);
    let slim = slim.build();

    let mut window = open_window(full.cx(), "main");
    window.resize(full.cx(), 1024, 768);
    println!("right context: {}", window.render(full.cx()));
    println!("wrong context: {}", window.render(slim.cx()));
    window.resize(slim.cx(), 640, 480);
    println!("after a resize with the wrong context: {}", window.render(full.cx()));
    println!("OUTCOME silent: the hooks of the other registry ran on this scope");
}
