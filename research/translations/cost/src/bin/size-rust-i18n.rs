//! rust-i18n `i18n!`/`t!` with the same messages in YAML (check 5, `probe -- size`).
#![forbid(unsafe_code)]

use std::hint::black_box;

fn main() {
    println!("{}", rust_i18n_blog::comments("en", black_box(3)));
    println!("{}", rust_i18n_blog::read_more("en"));
}
