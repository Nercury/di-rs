//! Docs, base crate's role: "Scope<P> is a type of this crate, so the orphan rule keeps the
//! base crate from implementing Display, PartialEq or another foreign trait for it."
use std::fmt;

use di::Scope;
use wrong_turns::Window;

// `Window` stands for a type of this crate.
struct Local(Window);

impl fmt::Display for Scope<Local> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.title)
    }
}

impl PartialEq for Scope<Local> {
    fn eq(&self, other: &Self) -> bool {
        self.0.title == other.0.title
    }
}

fn main() {}
