//! Size baseline: prints the two strings the other size binaries format, with
//! std formatting only (check 5, `probe -- size`).
#![forbid(unsafe_code)]

use std::hint::black_box;

fn main() {
    println!("{} comments", black_box(3));
    println!("{}", black_box("Read more"));
}
