//! A and B are both direct dependencies; A's `b-integration` feature is not enabled.
fn main() {
    println!("CARGO case=direct-b {} {}", cb_a::describe(), cb_b::describe());
}
