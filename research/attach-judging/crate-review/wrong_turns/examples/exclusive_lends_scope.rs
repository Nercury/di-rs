//! The other half of ok_hook_reaches_scope: an exclusive event cannot lend the scope it is
//! emitted on, so its hooks cannot reach that scope. Has to be rejected.
use di::{Builder, EventMut, Scope};
use wrong_turns::Window;

struct Repaint;

impl EventMut for Repaint {
    type Parent = Window;
    type Args<'a> = &'a Scope<Window>;
}

fn main() {
    let registry = Builder::new().build();
    let cx = registry.cx();
    let mut window = cx.create(Window::new("main"));
    cx.emit_mut::<Repaint>(&mut window, &mut &window);
}
