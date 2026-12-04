//! Wrong turn: the parent type is written nowhere.
use di::Builder;

fn main() {
    let mut builder = Builder::new();
    builder.attach(|_, window| window.dark = true);
    let _registry = builder.build();
}
