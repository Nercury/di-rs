//! i18n-embed `FluentLanguageLoader` + rust-embed + `fl!` over the same files
//! (check 5, `probe -- size`).
#![forbid(unsafe_code)]

use std::hint::black_box;

fn main() {
    println!("{}", i18n_embed_blog::comments(black_box(3)));
    println!("{}", i18n_embed_blog::read_more());
}
