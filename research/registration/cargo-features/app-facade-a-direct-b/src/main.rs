//! Facade with feature `a`, and B as a direct dependency of the app instead of facade/b.
fn main() {
    println!("CARGO case=facade-a-direct-b {} {}", cb_facade::describe(), cb_b::describe());
}
