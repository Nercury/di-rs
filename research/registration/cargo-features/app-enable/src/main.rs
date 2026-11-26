//! The app enables A's `b-integration` feature explicitly.
fn main() {
    println!("CARGO case=enable {} {}", cb_a::describe(), cb_b::describe());
}
