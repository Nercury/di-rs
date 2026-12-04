//! Question: `build` is must_use. What does a dropped registry look like?
#![deny(unused_must_use)]
use di::Builder;

fn main() {
    let builder = Builder::new();
    builder.build();
}
