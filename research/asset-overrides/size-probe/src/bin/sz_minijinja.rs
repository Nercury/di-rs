//! minijinja rendering one embedded template with extends + include: the
//! engine's code size.
fn main() {
    let mut env = minijinja::Environment::new();
    env.add_template(
        "base.html",
        "<h1>{% block title %}{{ t }}{% endblock %}</h1>{% include 'p.html' %}",
    )
    .unwrap();
    env.add_template("p.html", "<p>{{ t }}</p>").unwrap();
    env.add_template(
        "child.html",
        "{% extends 'base.html' %}{% block title %}[c] {{ super() }}{% endblock %}",
    )
    .unwrap();
    let t = std::hint::black_box("x");
    println!(
        "{}",
        env.get_template("child.html")
            .unwrap()
            .render(minijinja::context! { t })
            .unwrap()
    );
}
