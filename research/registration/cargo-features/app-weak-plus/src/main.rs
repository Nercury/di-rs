//! `b-extras` together with `b-integration`, which enables A's optional dependency on B.
fn main() {
    println!("CARGO case=weak-plus {} {}", cb_a::describe(), cb_b::describe());
}
