//! Wrong turn: a constructor borrows configuration from a local.
use di::Builder;
use wrong_turns::Window;

struct Titled(String);

fn main() {
    let prefix = String::from("mod: ");
    let mut builder = Builder::new();
    builder.attach(|_, window: &mut Window| Titled(format!("{prefix}{}", window.title)));
    let _registry = builder.build();
}
