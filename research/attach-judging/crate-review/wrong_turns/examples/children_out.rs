//! Gap: a function that hands out the parent and one child, both mutable, cannot be written.
//! `Children::get_mut` borrows from the handle, a local, and not from the scope.
use di::Scope;
use wrong_turns::{Logger, Window};

fn window_and_logger(scope: &mut Scope<Window>) -> Option<(&mut Window, &mut Logger)> {
    let (window, mut children) = Scope::parts(scope);
    let logger = children.get_mut::<Logger>()?;
    Some((window, logger))
}

fn main() {
    let registry = di::Builder::new().build();
    let mut window = registry.cx().create(Window::new("main"));
    let _ = window_and_logger(&mut window);
}
