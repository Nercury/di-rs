//! Must not compile: inventory accepts only values of a type that has `inventory::collect!`.
struct NotCollected;

inventory::submit! { NotCollected }

fn main() {}
