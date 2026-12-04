// A mod attaches a marker so that others can ask "is this mod present?".
use core::Window;

pub struct SpellCheck;

fn main() {
    let mut builder = di::Builder::new();
    builder.attach(|_, _: &mut Window| SpellCheck);
    let registry = builder.build();
    let window = core::open_window(registry.cx(), "main");
    println!("child::<SpellCheck>() is_some: {}", window.child::<SpellCheck>().is_some());
    println!("child_count: {}", window.child_count());
}
