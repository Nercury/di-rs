//! fluent-templates `static_loader!` over the same files (check 5, `probe -- size`).
#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::collections::HashMap;
use std::hint::black_box;

use fluent_templates::fluent_bundle::FluentValue;
use fluent_templates::{Loader, langid};

fn main() {
    let en = langid!("en");
    let args = HashMap::from([(Cow::Borrowed("count"), FluentValue::from(black_box(3)))]);
    println!("{}", fluent_templates_blog::LOCALES.lookup_with_args(&en, "blog-comments", &args));
    println!("{}", fluent_templates_blog::read_more(&en));
}
