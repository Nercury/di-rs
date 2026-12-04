//! Wrong turn: the scope's own operations called as methods, as on most types.
use di::Builder;
use wrong_turns::{Logger, Window};

fn main() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| Logger { resizes: 0 });
    let registry = builder.build();
    let window = registry.cx().create(Window::new("main"));
    let _logger = window.child::<Logger>();
    let _count = window.child_count();
    let _bare = window.into_parent();
}
