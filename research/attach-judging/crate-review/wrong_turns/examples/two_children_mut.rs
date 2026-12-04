//! Gap: the holder of a scope wants two children mutable at once.
use di::{Builder, Scope};
use wrong_turns::{Logger, Window};

struct Other(u32);

fn main() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| Logger { resizes: 0 });
    builder.attach(|_, _: &mut Window| Other(0));
    let registry = builder.build();
    let mut window = registry.cx().create(Window::new("main"));
    let (_, mut children) = Scope::parts(&mut window);
    let logger = children.get_mut::<Logger>().unwrap();
    let other = children.get_mut::<Other>().unwrap();
    logger.resizes += other.0;
}
