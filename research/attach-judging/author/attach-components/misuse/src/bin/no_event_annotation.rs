// Mistake: the hook does not say which event it hooks.
use editor_core::Window;
struct Counter(u32);
fn main() {
    let mut registry = di::Registry::new();
    registry.attach(|_, _: &mut Window| Counter(0)).on(|_, counter, _| counter.0 += 1);
}
