//! Docs, mod crate's role: "A constructor that returns () is a patch, and one that ends in a
//! stray ; returns (): what it built dies inside it. ... A child type of the mod's own can be
//! marked must_use for the same effect."
//!
//! With the lint denied: the marked child is caught, the unmarked one is not.
#![deny(unused_must_use)]
use di::Builder;
use wrong_turns::Window;

#[must_use = "a counter counts only while it rides along with a window"]
struct Marked(u32);

struct Unmarked(u32);

fn marked() -> Marked {
    Marked(0)
}

fn main() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| {
        Marked(0); // FORM literal of a marked type
    });
    builder.attach(|_, _: &mut Window| {
        marked(); // FORM call that returns a marked type
    });
    builder.attach(|_, _: &mut Window| {
        Unmarked(0); // FORM literal of an unmarked type
    });
    let _registry = builder.build();
}
