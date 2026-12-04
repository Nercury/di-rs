// Mistake (by the author of the middle mod): the value is built directly, not through `cx.create`.
// Its mods then never run.
use core::{Log, Window};
use di::Builder;

struct Middle {
    tags: Vec<&'static str>,
}

fn main() {
    let _log = Log::new();
    let mut builder = Builder::new();
    builder.attach(|_cx, _window: &mut Window| Middle { tags: Vec::new() }); // no cx.create
    builder.attach(|_, middle: &mut Middle| middle.tags.push("inner mod ran"));
    let registry = builder.build();
    let window = core::open_window(registry.cx(), "main");
    println!("tags: {:?}", window.child::<Middle>().map(|middle| middle.tags.clone()));
}
