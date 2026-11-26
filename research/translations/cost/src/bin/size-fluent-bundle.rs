//! fluent-bundle on its own: parse the blog's `en` file (embedded here with
//! `include_str!`, no catalogue or linkme involved), one `FluentBundle`,
//! format the two messages (check 5, `probe -- size`).
#![forbid(unsafe_code)]

use std::hint::black_box;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};

fn main() {
    let source = include_str!("../../../feature-blog/locales/en/blog.ftl");
    let resource = FluentResource::try_new(source.to_owned()).expect("parses");
    let mut bundle = FluentBundle::new(vec!["en".parse().expect("valid")]);
    bundle.set_use_isolating(false);
    bundle.add_resource(&resource).expect("no duplicate ids");
    let mut args = FluentArgs::new();
    args.set("count", black_box(3));
    let mut errors = Vec::new();
    for (id, args) in [("blog-comments", Some(&args)), ("blog-read-more", None)] {
        let pattern = bundle.get_message(id).and_then(|m| m.value()).expect("message");
        println!("{}", bundle.format_pattern(pattern, args, &mut errors));
    }
}
