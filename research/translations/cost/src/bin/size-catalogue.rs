//! fluent-bundle through this build's `catalogue::Stack` (layer list, merge
//! report, linkme registry), over feature-blog's catalogue (check 5,
//! `probe -- size`). The difference to `size-fluent-bundle` is what the
//! catalogue layer costs.
#![forbid(unsafe_code)]

use std::hint::black_box;

use catalogue::Stack;
use fluent_bundle::FluentArgs;

fn main() {
    let stack = Stack::new().base(feature_blog::catalogue()).expect("parses");
    let built = stack.bundle(&"en".parse().expect("valid"));
    let bundle = &built.bundle;
    let mut args = FluentArgs::new();
    args.set("count", black_box(3));
    let mut errors = Vec::new();
    for (id, args) in [("blog-comments", Some(&args)), ("blog-read-more", None)] {
        let pattern = bundle.get_message(id).and_then(|m| m.value()).expect("message");
        println!("{}", bundle.format_pattern(pattern, args, &mut errors));
    }
}
