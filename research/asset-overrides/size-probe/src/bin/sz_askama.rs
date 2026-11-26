//! askama rendering the same structure, compiled to Rust code.
use askama::Template;

#[derive(Template)]
#[template(
    source = "<h1>{% block title %}{{ t }}{% endblock %}</h1><p>{{ t }}</p>",
    ext = "html"
)]
struct Page<'a> {
    t: &'a str,
}

fn main() {
    let t = std::hint::black_box("x");
    println!("{}", Page { t }.render().unwrap());
}
