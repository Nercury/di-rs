// Mistake: a mod of a type that has no slot (a value another mod attaches, not built as a parent).
use mod_clock::Clock;
struct Hand;
fn main() {
    let mut registry = di::Registry::new();
    registry.attach(|_, clock: &mut Clock| {
        clock.ticks += 1;
        Hand
    });
}
