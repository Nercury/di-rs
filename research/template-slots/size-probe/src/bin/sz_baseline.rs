//! Baseline: prints a fixed string, no template engine.
#![forbid(unsafe_code)]

fn main() {
    println!("{}", std::hint::black_box("baseline"));
}
