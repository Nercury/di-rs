//! The app enables A's weak `b-extras` (`cb-b?/extras`) and depends on B directly.
fn main() {
    println!("CARGO case=weak {} {}", cb_a::describe(), cb_b::describe());
}
