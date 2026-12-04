//! Question: the docs promise that the registry and a scope stay usable after a panic in a
//! constructor or a hook. Does `catch_unwind` take a closure that uses a `Cx` or a `&Scope`
//! without `AssertUnwindSafe`?
use std::panic::catch_unwind;

use di::Builder;
use wrong_turns::Window;

fn main() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| -> u8 { panic!("a mod fails") });
    let registry = builder.build();
    let cx = registry.cx();
    let caught = catch_unwind(|| cx.create(Window::new("main")).size);
    assert!(caught.is_err());

    let scope = cx.create(String::new());
    let caught = catch_unwind(|| scope.len());
    assert!(caught.is_ok());
}
